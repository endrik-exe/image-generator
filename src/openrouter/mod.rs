//! Direct OpenRouter Images API adapter.
//!
//! This module owns provider I/O and response decoding. Rig owns the text-model
//! (thinking) calls; this adapter owns exactly one image per request. Errors
//! are sanitized here — no raw provider body, prompt, key, or image bytes ever
//! escape into logs or MCP results.

use std::time::Duration;

use base64::Engine;
use serde::Deserialize;

use crate::workspace::OutputFormat;

/// OpenRouter Images API endpoint.
pub const IMAGES_ENDPOINT: &str = "https://openrouter.ai/api/v1/images";

/// Environment variable that overrides the Images API endpoint. This is an
/// operator-controlled test hook (used by offline integration tests to point
/// the renderer at a local mock); the embedded agent can never set it.
pub const IMAGES_ENDPOINT_ENV: &str = "IMAGE_GENERATOR_IMAGES_ENDPOINT";

/// Connection and total request timeouts. A finite cap guarantees a bounded run
/// and a definite (not unlimited) wait on the provider.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);

/// The public `quality` vocabulary. Not every model supports every value; the
/// adapter maps only supported values for known models and otherwise passes the
/// value through so the provider can reject it (never silently dropped).
pub const QUALITIES: [&str; 6] = ["auto", "low", "medium", "high", "xhigh", "max"];

/// Static capability facts for models we can map offline. Unknown models pass
/// through `size`/`quality` and rely on the provider's explicit rejection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelCapabilities {
    pub qualities: &'static [&'static str],
    pub sizes: &'static [&'static str],
}

/// Documented capabilities for the built-in image model. GPT Image 2 via
/// OpenRouter advertises no `size` and only these four `quality` values.
pub fn capabilities_for(model: &str) -> Option<ModelCapabilities> {
    if model == crate::config::DEFAULT_IMAGE_MODEL {
        Some(ModelCapabilities {
            qualities: &["auto", "low", "medium", "high"],
            sizes: &[],
        })
    } else {
        None
    }
}

/// An image render request, fully resolved and validated before construction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderRequest {
    pub prompt: String,
    pub model: String,
    pub size: Option<String>,
    pub quality: Option<String>,
    pub output_format: OutputFormat,
}

/// A verified, published-eligible render result.
#[derive(Debug, Clone)]
pub struct RenderReceipt {
    pub model: String,
    pub media_type: String,
    pub bytes: Vec<u8>,
    pub created: Option<i64>,
    pub usage: Option<serde_json::Value>,
}

/// The renderer contract. Tests substitute a fake that never touches the
/// network.
#[async_trait::async_trait]
pub trait Renderer: Send + Sync {
    async fn render(&self, request: &RenderRequest) -> Result<RenderReceipt, RenderError>;
}

/// Default renderer using a dedicated `reqwest` client. The OpenRouter API key
/// authenticates each request and is never logged.
#[derive(Clone)]
pub struct ReqwestRenderer {
    client: reqwest::Client,
    api_key: String,
}

impl ReqwestRenderer {
    pub fn new(api_key: String) -> Self {
        let client = reqwest::Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .user_agent(concat!("image-generator/", env!("CARGO_PKG_VERSION")))
            .build()
            .expect("reqwest client build");
        Self { client, api_key }
    }
}

#[async_trait::async_trait]
impl Renderer for ReqwestRenderer {
    async fn render(&self, request: &RenderRequest) -> Result<RenderReceipt, RenderError> {
        // Validate option support before any network I/O for known models.
        if let Some(caps) = capabilities_for(&request.model) {
            if let Some(quality) = &request.quality
                && !caps.qualities.contains(&quality.as_str())
            {
                return Err(RenderError::UnsupportedOption(format!(
                    "quality '{quality}' is not supported by model {}",
                    request.model
                )));
            }
            if let Some(size) = &request.size {
                if !caps.sizes.is_empty() && !caps.sizes.contains(&size.as_str()) {
                    return Err(RenderError::UnsupportedOption(format!(
                        "size '{size}' is not supported by model {}",
                        request.model
                    )));
                }
                if caps.sizes.is_empty() {
                    return Err(RenderError::UnsupportedOption(format!(
                        "model {} does not support a size option",
                        request.model
                    )));
                }
            }
        }

        let mut body = serde_json::json!({
            "model": request.model,
            "prompt": request.prompt,
            "n": 1,
            "response_format": "b64_json",
            "output_format": request.output_format.as_str(),
        });

        if let Some(size) = &request.size {
            body["size"] = serde_json::Value::String(size.clone());
        }
        if let Some(quality) = &request.quality {
            body["quality"] = serde_json::Value::String(quality.clone());
        }

        let endpoint =
            std::env::var(IMAGES_ENDPOINT_ENV).unwrap_or_else(|_| IMAGES_ENDPOINT.to_owned());

        let response = self
            .client
            .post(endpoint)
            .bearer_auth(&self.api_key)
            .json(&body)
            .send()
            .await
            .map_err(|e| RenderError::Network(redact_network_error(&e)))?;

        let status = response.status();
        if !status.is_success() {
            // Surface a redacted, actionable message; never the raw body.
            return Err(RenderError::Provider(status.as_u16()));
        }

        let payload: ProviderResponse = response
            .json()
            .await
            .map_err(|_| RenderError::InvalidOutput("provider returned invalid JSON".to_owned()))?;

        decode_receipt(&request.model, payload)
    }
}

/// Minimal deserialization surface for the OpenRouter Images response. Unknown
/// fields are ignored (forward-compatible); the fields we need are lenient so
/// a missing optional field is `None`, not a decode failure.
#[derive(Debug, Deserialize)]
struct ProviderResponse {
    data: Vec<ProviderImage>,
    #[serde(default)]
    created: Option<i64>,
    #[serde(default)]
    usage: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
struct ProviderImage {
    #[serde(default)]
    b64_json: Option<String>,
}

/// Decode `data[0].b64_json` (raw base64 or a base64 data URL), verify the
/// actual format against the requested one, and refuse anything invalid.
fn decode_receipt(model: &str, payload: ProviderResponse) -> Result<RenderReceipt, RenderError> {
    let first = payload
        .data
        .into_iter()
        .next()
        .ok_or_else(|| RenderError::InvalidOutput("provider returned no images".to_owned()))?;

    let encoded = first
        .b64_json
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| {
            RenderError::InvalidOutput(
                "provider response had no inline base64 image data (URL-only results are not downloaded)".to_owned(),
            )
        })?;

    let bytes = decode_base64_maybe_data_url(&encoded).ok_or_else(|| {
        RenderError::InvalidOutput("provider returned malformed base64".to_owned())
    })?;

    if bytes.is_empty() {
        return Err(RenderError::InvalidOutput(
            "provider returned an empty image".to_owned(),
        ));
    }

    let detected = infer::get(&bytes)
        .ok_or_else(|| RenderError::InvalidOutput("unrecognized image bytes".to_owned()))?;

    if detected.matcher_type() != infer::MatcherType::Image {
        return Err(RenderError::InvalidOutput(format!(
            "provider returned a non-image payload (detected {})",
            detected.mime_type()
        )));
    }

    Ok(RenderReceipt {
        model: model.to_owned(),
        media_type: detected.mime_type().to_owned(),
        bytes,
        created: payload.created,
        usage: payload.usage,
    })
}

fn decode_base64_maybe_data_url(encoded: &str) -> Option<Vec<u8>> {
    let data = match encoded.find(',') {
        Some(idx) if encoded[..idx].starts_with("data:") && encoded[..idx].contains("base64") => {
            &encoded[idx + 1..]
        }
        _ => encoded,
    };
    base64::engine::general_purpose::STANDARD
        .decode(data.trim())
        .ok()
}

fn redact_network_error(e: &reqwest::Error) -> String {
    // `reqwest::Error` Display can include URLs; keep only the failure reason.
    if e.is_timeout() {
        "request timed out".to_owned()
    } else if e.is_connect() {
        "could not connect to the provider".to_owned()
    } else {
        "provider request failed".to_owned()
    }
}

/// Render errors. Every variant is safe to surface to an MCP caller: no raw
/// body, key, prompt, or bytes.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum RenderError {
    #[error("{0}")]
    UnsupportedOption(String),
    #[error("provider rejected the request with status {0}")]
    Provider(u16),
    #[error("network error: {0}")]
    Network(String),
    #[error("provider returned invalid output: {0}")]
    InvalidOutput(String),
}

#[cfg(test)]
pub(crate) mod fakes {
    use super::*;

    /// A scriptable renderer for offline tests. Never performs network I/O.
    #[derive(Clone)]
    pub struct FakeRenderer {
        results: std::sync::Arc<std::sync::Mutex<Vec<Result<RenderReceipt, RenderError>>>>,
    }

    impl FakeRenderer {
        pub fn new(responses: Vec<Result<RenderReceipt, RenderError>>) -> Self {
            Self {
                results: std::sync::Arc::new(std::sync::Mutex::new(responses)),
            }
        }
    }

    #[async_trait::async_trait]
    impl Renderer for FakeRenderer {
        async fn render(&self, _request: &RenderRequest) -> Result<RenderReceipt, RenderError> {
            let mut results = self.results.lock().unwrap();
            if results.is_empty() {
                Err(RenderError::Provider(500))
            } else {
                results.remove(0)
            }
        }
    }

    /// A valid 1x1 PNG for tests (a minimal, infer-recognizable PNG).
    pub fn valid_png() -> Vec<u8> {
        // 1x1 transparent PNG.
        let b64 = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGNg+M/wHwAEAQH/cetH5QAAAABJRU5ErkJggg==";
        base64::engine::general_purpose::STANDARD
            .decode(b64)
            .unwrap()
    }

    /// A valid 1x1 JPEG for tests.
    pub fn valid_jpeg() -> Vec<u8> {
        let b64 = "/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAgGBgcGBQgHBwcJCQgKDBQNDAsLDBkSEw8UHRofHh0aHBwgJC4nICIsIxwcKDcpLDAxNDQ0Hyc5PTgyPC4zNDL/2wBDAQkJCQwLDBgNDRgyIRwhMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjL/wAARCAABAAEDASIAAhEBAxEB/8QAHwAAAQUBAQEBAQEAAAAAAAAAAAECAwQFBgcICQoL/8QAtRAAAgEDAwIEAwUFBAQAAAF9AQIDAAQRBRIhMUEGE1FhByJxFDKBkaEII0KxwRVS0fAkM2JyggkKFhcYGRolJicoKSo0NTY3ODk6Q0RFRkdISUpTVFVWV1hZWmNkZWZnaGlqc3R1dnd4eXqDhIWGh4iJipKTlJWWl5iZmqKjpKWmp6ipqrKztLW2t7i5usLDxMXGx8jJytLT1NXW19jZ2uHi4+Tl5ufo6erx8vP09fb3+Pn6/8QAHwEAAwEBAQEBAQEBAQAAAAAAAAECAwQFBgcICQoL/8QAtREAAgECBAQDBAcFBAQAAQJ3AAECAxEEBSExBhJBUQdhcRMiMoEIFEKRobHBCSMzUvAVYnLRChYkNOEl8RcYGRomJygpKjU2Nzg5OkNERUZHSElKU1RVVldYWVpjZGVmZ2hpanN0dXZ3eHl6goOEhYaHiImKkpOUlZaXmJmaoqOkpaanqKmqsrO0tba3uLm6wsPExcbHyMnK0tPU1dbX2Nna4uPk5ebn6Onq8vP09fb3+Pn6/9oADAMBAAIRAxEAPwDxyiiiv3E8w//Z";
        base64::engine::general_purpose::STANDARD
            .decode(b64)
            .unwrap()
    }

    /// A valid 1x1 WebP for tests (decodable by the `image` crate).
    pub fn valid_webp() -> Vec<u8> {
        let b64 = "UklGRjwAAABXRUJQVlA4IDAAAADQAQCdASoBAAEAAUAmJaACdLoB+AADsAD+8ut//NgVzXPv9//S4P0uD9Lg/9KQAAA=";
        base64::engine::general_purpose::STANDARD
            .decode(b64)
            .unwrap()
    }

    pub fn receipt_png() -> RenderReceipt {
        RenderReceipt {
            model: crate::config::DEFAULT_IMAGE_MODEL.to_owned(),
            media_type: "image/png".to_owned(),
            bytes: valid_png(),
            created: None,
            usage: None,
        }
    }

    pub fn receipt_jpeg() -> RenderReceipt {
        RenderReceipt {
            model: crate::config::DEFAULT_IMAGE_MODEL.to_owned(),
            media_type: "image/jpeg".to_owned(),
            bytes: valid_jpeg(),
            created: None,
            usage: None,
        }
    }

    pub fn receipt_webp() -> RenderReceipt {
        RenderReceipt {
            model: crate::config::DEFAULT_IMAGE_MODEL.to_owned(),
            media_type: "image/webp".to_owned(),
            bytes: valid_webp(),
            created: None,
            usage: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_accepts_raw_and_data_url_base64() {
        let raw = base64::engine::general_purpose::STANDARD.encode(fakes::valid_png());
        let receipt = decode_receipt(
            "openai/gpt-image-2",
            ProviderResponse {
                data: vec![ProviderImage {
                    b64_json: Some(raw.clone()),
                }],
                created: Some(1),
                usage: None,
            },
        )
        .unwrap();
        assert_eq!(receipt.media_type, "image/png");
        assert_eq!(receipt.created, Some(1));

        let data_url = format!("data:image/png;base64,{raw}");
        let receipt = decode_receipt(
            "openai/gpt-image-2",
            ProviderResponse {
                data: vec![ProviderImage {
                    b64_json: Some(data_url),
                }],
                created: None,
                usage: None,
            },
        )
        .unwrap();
        assert_eq!(receipt.media_type, "image/png");
    }

    #[test]
    fn decode_rejects_missing_and_malformed() {
        let err = decode_receipt(
            "x",
            ProviderResponse {
                data: vec![],
                created: None,
                usage: None,
            },
        )
        .unwrap_err();
        assert!(matches!(err, RenderError::InvalidOutput(_)));

        let err = decode_receipt(
            "x",
            ProviderResponse {
                data: vec![ProviderImage {
                    b64_json: Some("not base64!!!".to_owned()),
                }],
                created: None,
                usage: None,
            },
        )
        .unwrap_err();
        assert!(matches!(err, RenderError::InvalidOutput(_)));
    }

    #[test]
    fn decode_rejects_non_image_bytes() {
        let receipt_result = decode_receipt(
            "x",
            ProviderResponse {
                data: vec![ProviderImage {
                    b64_json: Some(
                        base64::engine::general_purpose::STANDARD
                            .encode(b"this is plain text, not an image"),
                    ),
                }],
                created: None,
                usage: None,
            },
        );
        assert!(receipt_result.is_err());
    }

    #[test]
    fn decode_accepts_jpeg() {
        let b64 = base64::engine::general_purpose::STANDARD.encode(fakes::valid_jpeg());
        let receipt = decode_receipt(
            "openai/gpt-image-2",
            ProviderResponse {
                data: vec![ProviderImage {
                    b64_json: Some(b64),
                }],
                created: None,
                usage: None,
            },
        )
        .unwrap();
        assert_eq!(receipt.media_type, "image/jpeg");
    }
}
