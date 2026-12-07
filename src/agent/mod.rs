//! Generation coordination and the request-scoped Rig agent.
//!
//! The host builds a fresh agent per request, binds the destination, render
//! settings, and overwrite policy in Rust (never in model-controlled
//! arguments), registers exactly one private `render_image` tool, and runs the
//! bounded tool loop. A committed publication receipt is the only source of
//! truth; the model's closing prose is ignored.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rig::agent::AgentBuilder;
use rig::tool::{Tool, ToolContext, ToolOutput};
use serde::Deserialize;
use serde_json::json;

use crate::openrouter::{RenderError, RenderRequest, Renderer};
use crate::workspace::{self, Destination, OutputFormat};

/// Cap on agent model turns (including the initial call and retries).
pub const MAX_TURNS: usize = 6;

/// Cap on total agent elapsed time; a run that exceeds it is an error.
pub const AGENT_TIMEOUT: Duration = Duration::from_secs(180);

/// Private tool name exposed to the thinking model.
pub const RENDER_TOOL_NAME: &str = "render_image";

/// A fully-resolved generation request from the MCP boundary.
#[derive(Debug, Clone)]
pub struct GenerationRequest {
    /// Caller's visual brief (validated for length before reaching here).
    pub brief: String,
    /// Parsed, validated destination.
    pub destination: Destination,
    /// Whether an explicit existing filename may be replaced.
    pub overwrite: bool,
    /// Effective image model (explicit override or configured default).
    pub image_model: String,
    /// Optional requested size (validated for length).
    pub size: Option<String>,
    /// Optional requested quality (validated against the public vocabulary).
    pub quality: Option<String>,
    /// Canonical project root.
    pub root: PathBuf,
}

/// The verified result handed back to the MCP layer.
#[derive(Debug, Clone)]
pub struct PublicationReceipt {
    pub path: String,
    pub absolute_path: String,
    pub model: String,
    pub media_type: String,
    pub bytes: u64,
    pub created: Option<i64>,
    pub usage: Option<serde_json::Value>,
    pub prompt: String,
    pub requested_size: Option<String>,
}

/// Errors from the generation coordinator. All variants are redacted and safe
/// to surface as MCP error content.
#[derive(Debug, thiserror::Error)]
pub enum CoordinatorError {
    #[error("the agent failed before producing a verified image: {0}")]
    Agent(String),
    #[error("the agent produced no verified image")]
    NoReceipt,
    #[error("render failed: {0}")]
    Render(#[from] RenderError),
    #[error("invalid destination: {0}")]
    Workspace(#[from] workspace::WorkspaceError),
    #[error("the agent run exceeded its time budget")]
    TimedOut,
    #[error("the private render tool was invoked more than once")]
    RepeatedRender,
}

/// Shared request-local state between the tool and the coordinator.
#[derive(Default)]
struct RenderState {
    invocations: usize,
    receipt: Option<PublicationReceipt>,
}

/// The private render tool. Its arguments are deliberately narrow: the
/// enriched prompt and (for folder-only requests) a filename stem. Everything
/// else is bound by the host.
struct RenderImageTool {
    renderer: Arc<dyn Renderer>,
    destination: Destination,
    image_model: String,
    size: Option<String>,
    quality: Option<String>,
    overwrite: bool,
    root: PathBuf,
    state: Arc<Mutex<RenderState>>,
    count: Arc<AtomicUsize>,
}

#[derive(Debug, Deserialize)]
struct RenderArgs {
    prompt: String,
    #[serde(default)]
    filename_stem: Option<String>,
}

/// Tool error. Separately classified so the model receives actionable feedback
/// while the host keeps the real error for its own reporting.
#[derive(Debug, thiserror::Error)]
enum RenderToolError {
    #[error("{0}")]
    Message(String),
}

impl Tool for RenderImageTool {
    const NAME: &'static str = RENDER_TOOL_NAME;

    type Args = RenderArgs;
    type Output = ToolOutput;
    type Error = RenderToolError;

    fn description(&self) -> String {
        "Render exactly one image. Provide the enriched visual prompt and, only \
         when the host asked for a filename, a short lowercase kebab-case \
         filename stem (no path, no extension). You may call this tool at most \
         once."
            .to_owned()
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "properties": {
                "prompt": {
                    "type": "string",
                    "description": "The enriched visual prompt to render."
                },
                "filename_stem": {
                    "type": "string",
                    "description": "Short lowercase kebab-case stem used only for folder-only output; omit when a filename was supplied."
                }
            },
            "required": ["prompt"]
        })
    }

    async fn call(
        &self,
        _ctx: &mut ToolContext,
        args: RenderArgs,
    ) -> Result<ToolOutput, RenderToolError> {
        // At most one authorized render per request.
        let prev = self.count.fetch_add(1, Ordering::SeqCst);
        if prev > 0 {
            return Err(RenderToolError::Message(
                "render_image was already invoked; refusing a second render".to_owned(),
            ));
        }

        match self.execute(args).await {
            Ok(output) => Ok(output),
            // A failed execution cannot retry: record the attempt and fail.
            Err((e, feedback)) => {
                let mut state = self.state.lock().unwrap();
                state.invocations += 1;
                // Tool errors do not carry paths or secrets; the feedback is
                // the model-visible string, while the host keeps `e`.
                Err(RenderToolError::Message(format!("{feedback} ({e})")))
            }
        }
    }
}

impl RenderImageTool {
    async fn execute(&self, args: RenderArgs) -> Result<ToolOutput, (String, String)> {
        let prompt = args.prompt.trim().to_owned();
        if prompt.is_empty() {
            return Err((
                "empty prompt".to_owned(),
                "prompt must be nonblank".to_owned(),
            ));
        }
        if prompt.chars().count() > 32_000 {
            return Err((
                "prompt too long".to_owned(),
                "prompt must be at most 32000 characters".to_owned(),
            ));
        }

        // Folders need a validated stem; explicit files must not get one.
        let stem = match (&self.destination, args.filename_stem.as_deref()) {
            (Destination::Folder { .. }, Some(s)) => Some(
                workspace::validate_stem(s)
                    .map_err(|e| ("invalid filename stem".to_string(), e.to_string()))?,
            ),
            (Destination::Folder { .. }, None) => {
                return Err((
                    "missing filename stem".to_owned(),
                    "folder-only output requires a kebab-case filename stem".to_owned(),
                ));
            }
            (Destination::File { .. }, _) => None,
        };

        // Resolve the final path inside the root, rejecting reparse points.
        let (rel_path, abs_path) =
            workspace::resolve_absolute(&self.root, &self.destination, stem.as_deref())
                .map_err(|e| (format!("unsafe destination: {e}"), e.to_string()))?;

        // Preflight a known collision before any paid provider call.
        if !self.overwrite && workspace::check_existing(&abs_path) {
            return Err((
                "destination collision".to_owned(),
                "destination already exists; use overwrite with an explicit filename".to_owned(),
            ));
        }

        let format = self.destination.format();
        let request = RenderRequest {
            prompt: prompt.clone(),
            model: self.image_model.clone(),
            size: self.size.clone(),
            quality: self.quality.clone(),
            output_format: format,
        };

        let receipt = self.renderer.render(&request).await.map_err(|e| {
            let feedback = match &e {
                RenderError::Network(_) | RenderError::Provider(_) => {
                    "the image provider failed; no image was produced".to_owned()
                }
                RenderError::UnsupportedOption(msg) => msg.clone(),
                RenderError::InvalidOutput(msg) => msg.clone(),
            };
            (format!("{e}"), feedback)
        })?;

        // Cross-check the detected format against the destination encoding.
        if format.media_type() != receipt.media_type {
            let msg = format!(
                "provider returned {} but destination requires {}",
                receipt.media_type,
                format.media_type()
            );
            return Err((msg.clone(), msg));
        }

        let bytes = workspace::publish(&self.root, &abs_path, &receipt.bytes, self.overwrite)
            .map_err(|e| (format!("publication failed: {e}"), e.to_string()))?;

        let publication = PublicationReceipt {
            path: rel_path.to_string_lossy().into_owned(),
            absolute_path: abs_path.to_string_lossy().into_owned(),
            model: receipt.model.clone(),
            media_type: receipt.media_type.clone(),
            bytes,
            created: receipt.created,
            usage: receipt.usage.clone(),
            prompt: prompt.clone(),
            requested_size: self.size.clone(),
        };

        let mut state = self.state.lock().unwrap();
        state.invocations += 1;
        state.receipt = Some(publication);

        // Minimal acknowledgement: never send disk paths, keys, or image bytes
        // back through the thinking model.
        Ok(ToolOutput::json(json!({
            "status": "rendered",
            "media_type": receipt.media_type,
            "bytes": bytes
        })))
    }
}

/// A source of the erased completion model the agent uses. Production resolves
/// the configured thinking model through the OpenRouter provider; tests supply
/// a mock.
pub trait ThinkingProvider: Send + Sync {
    fn model(&self) -> Result<rig::DynModel<rig::operation::Completion>, CoordinatorError>;
}

/// Production provider backed by the user's OpenRouter key.
pub struct OpenRouterThinkingProvider {
    api_key: String,
    model: String,
}

impl OpenRouterThinkingProvider {
    pub fn new(api_key: String, model: String) -> Self {
        Self { api_key, model }
    }
}

impl ThinkingProvider for OpenRouterThinkingProvider {
    fn model(&self) -> Result<rig::DynModel<rig::operation::Completion>, CoordinatorError> {
        use rig::providers::openai::wire::{OPENROUTER, OpenAIConfig};

        let mut config =
            OpenAIConfig::with_key(&OPENROUTER, rig::wire::Secret::from(self.api_key.clone()));

        // Operator-controlled test hook: point the thinking model at a local
        // mock for offline end-to-end tests. The embedded agent cannot set it.
        if let Ok(base) = std::env::var(crate::agent::THINKING_BASE_URL_ENV) {
            config = config.with_base_url(base);
        }

        let client = config.client();
        Ok(client.chat(self.model.clone()).erase())
    }
}

/// Environment variable that overrides the thinking model's base URL (test hook).
pub const THINKING_BASE_URL_ENV: &str = "IMAGE_GENERATOR_THINKING_BASE_URL";

/// Run the request-scoped agent to completion, returning the verified
/// publication receipt (or an error). The model's prose is never trusted for
/// success; only the committed receipt counts.
pub async fn run_generation(
    thinking: &dyn ThinkingProvider,
    renderer: Arc<dyn Renderer>,
    request: GenerationRequest,
) -> Result<PublicationReceipt, CoordinatorError> {
    // Reject a known collision before building the agent or calling the model.
    // (Folder-only collisions need the stem, so those are checked in the tool.)
    if !request.overwrite
        && let Destination::File { .. } = &request.destination
    {
        let (_, abs) = workspace::resolve_absolute(&request.root, &request.destination, None)?;
        if workspace::check_existing(&abs) {
            return Err(workspace::WorkspaceError::Collision.into());
        }
    }

    let state = Arc::new(Mutex::new(RenderState::default()));
    let tool = RenderImageTool {
        renderer: renderer.clone(),
        destination: request.destination.clone(),
        image_model: request.image_model.clone(),
        size: request.size.clone(),
        quality: request.quality.clone(),
        overwrite: request.overwrite,
        root: request.root.clone(),
        state: state.clone(),
        count: Arc::new(AtomicUsize::new(0)),
    };

    let model = thinking.model()?;
    let brief = request.brief.clone();
    let needs_stem = request.destination.needs_stem();

    let agent = AgentBuilder::new(model)
        .preamble(preamble(needs_stem))
        .tool(tool)
        .build();

    let user_prompt = if needs_stem {
        format!(
            "Enrich this visual brief, then render it. Propose a short lowercase \
             kebab-case filename stem for the image.\n\nBrief:\n{brief}"
        )
    } else {
        format!("Enrich this visual brief, then render it exactly once.\n\nBrief:\n{brief}")
    };

    let outcome = tokio::time::timeout(
        AGENT_TIMEOUT,
        agent.prompt(user_prompt).max_turns(MAX_TURNS),
    )
    .await
    .map_err(|_| CoordinatorError::TimedOut)?;

    let _response = outcome.map_err(|e| CoordinatorError::Agent(e.to_string()))?;

    let state = state.lock().unwrap();
    state.receipt.clone().ok_or(CoordinatorError::NoReceipt)
}

fn preamble(needs_stem: bool) -> String {
    let stem_instruction = if needs_stem {
        "\nThe requested output is a folder, so also propose a short lowercase \
         kebab-case filename stem (a single component, no path, no extension, \
         no leading/trailing dash). Pass it as filename_stem."
    } else {
        "\nA filename was already supplied, so do NOT pass filename_stem."
    };

    format!(
        "You enrich frontend image briefs into a visual prompt for an image \
         model, then render the result.\n\
         - Preserve the requested subject, use case, visual identity, \
           composition, and any explicit text or negative constraints.\n\
         - Add useful detail where the brief leaves room: lighting, framing, \
           contrast, a clean background, or negative space for an overlay.\n\
         - Do not invent new requirements or substitute a different design.\n\
         - Call only the {RENDER_TOOL_NAME} tool, exactly once, with the \
           enriched prompt.{stem_instruction}\n\
         - You have no filesystem, shell, or network access and must not \
           request or reveal secrets. The host controls destinations, \
           permissions, and render options."
    )
}

/// Helper to map the media type to the matching output format (for tests).
pub fn output_format_for_media_type(media_type: &str) -> Option<OutputFormat> {
    match media_type {
        "image/png" => Some(OutputFormat::Png),
        "image/jpeg" => Some(OutputFormat::Jpeg),
        "image/webp" => Some(OutputFormat::Webp),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::openrouter::fakes::{FakeRenderer, receipt_jpeg, receipt_png, receipt_webp};
    use rig::test_utils::{MockCompletionModel, MockTurn};

    /// A thinking provider that hands back a scripted mock completion model.
    struct MockThinking {
        model: MockCompletionModel,
    }

    impl ThinkingProvider for MockThinking {
        fn model(&self) -> Result<rig::DynModel<rig::operation::Completion>, CoordinatorError> {
            Ok(self.model.clone().erase())
        }
    }

    fn file_request(root: PathBuf) -> GenerationRequest {
        GenerationRequest {
            brief: "a hero banner for a marketplace".to_owned(),
            destination: Destination::File {
                rel_dir: PathBuf::from("public/images"),
                file_name: "Hero.PNG".to_owned(),
                ext: "png".to_owned(),
            },
            overwrite: false,
            image_model: crate::config::DEFAULT_IMAGE_MODEL.to_owned(),
            size: None,
            quality: None,
            root,
        }
    }

    fn folder_request(root: PathBuf) -> GenerationRequest {
        GenerationRequest {
            brief: "a hero banner for a marketplace".to_owned(),
            destination: Destination::Folder {
                rel_dir: PathBuf::from("public/images/marketing"),
            },
            overwrite: false,
            image_model: crate::config::DEFAULT_IMAGE_MODEL.to_owned(),
            size: None,
            quality: None,
            root,
        }
    }

    #[tokio::test]
    async fn explicit_file_flow_publishes_and_reports_receipt() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_path_buf();

        // The agent's first turn calls render_image; the second is closing prose.
        let model = MockCompletionModel::from_turns([
            MockTurn::tool_call(
                "call_1",
                RENDER_TOOL_NAME,
                serde_json::json!({ "prompt": "a polished hero banner, clean background" }),
            ),
            MockTurn::text("The image was rendered."),
        ]);
        let thinking = MockThinking { model };

        let renderer = Arc::new(FakeRenderer::new(vec![Ok(receipt_png())]));

        let receipt = run_generation(&thinking, renderer, file_request(root.clone()))
            .await
            .unwrap();

        assert_eq!(receipt.path, "public/images/Hero.PNG");
        assert_eq!(receipt.media_type, "image/png");
        assert!(receipt.bytes > 0);
        assert!(receipt.usage.is_none());

        let abs = root.join("public/images/Hero.PNG");
        assert!(abs.exists());
    }

    #[tokio::test]
    async fn folder_flow_derives_webp_name_from_stem() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_path_buf();

        let model = MockCompletionModel::from_turns([
            MockTurn::tool_call(
                "call_1",
                RENDER_TOOL_NAME,
                serde_json::json!({
                    "prompt": "a polished hero banner, clean background",
                    "filename_stem": "hero-marketplace"
                }),
            ),
            MockTurn::text("done"),
        ]);
        let thinking = MockThinking { model };

        let renderer = Arc::new(FakeRenderer::new(vec![Ok(receipt_webp())]));

        let receipt = run_generation(&thinking, renderer, folder_request(root.clone()))
            .await
            .unwrap();

        assert_eq!(
            receipt.path,
            "public/images/marketing/hero-marketplace.webp"
        );
        let abs = root.join("public/images/marketing/hero-marketplace.webp");
        assert!(abs.exists());
    }

    #[tokio::test]
    async fn no_render_call_yields_no_receipt() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_path_buf();

        // The model never calls the tool; it only returns prose.
        let model = MockCompletionModel::from_turns([MockTurn::text("I have nothing to render.")]);
        let thinking = MockThinking { model };

        let renderer = Arc::new(FakeRenderer::new(vec![]));

        let err = run_generation(&thinking, renderer, file_request(root))
            .await
            .unwrap_err();
        assert!(matches!(err, CoordinatorError::NoReceipt));
    }

    #[tokio::test]
    async fn jpeg_file_flow_publishes_and_reports_receipt() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_path_buf();

        let model = MockCompletionModel::from_turns([
            MockTurn::tool_call(
                "call_1",
                RENDER_TOOL_NAME,
                serde_json::json!({ "prompt": "a polished hero banner" }),
            ),
            MockTurn::text("done"),
        ]);
        let thinking = MockThinking { model };

        let renderer = Arc::new(FakeRenderer::new(vec![Ok(receipt_jpeg())]));

        let request = GenerationRequest {
            brief: "a hero banner".to_owned(),
            destination: Destination::File {
                rel_dir: PathBuf::from("public/images"),
                file_name: "hero.jpg".to_owned(),
                ext: "jpg".to_owned(),
            },
            overwrite: false,
            image_model: crate::config::DEFAULT_IMAGE_MODEL.to_owned(),
            size: None,
            quality: None,
            root: root.clone(),
        };

        let receipt = run_generation(&thinking, renderer, request).await.unwrap();
        assert_eq!(receipt.path, "public/images/hero.jpg");
        assert_eq!(receipt.media_type, "image/jpeg");
        assert!(root.join("public/images/hero.jpg").exists());
    }
}
