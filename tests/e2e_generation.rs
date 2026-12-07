//! End-to-end integration tests: spawn the real binary and drive it through a
//! full generation using a local mock HTTP server for both the thinking model
//! (OpenRouter chat) and the Images API. No live or paid provider call is made.
//!
//! The mock server is operator-controlled via environment variables; the
//! embedded agent cannot set them.

use std::net::SocketAddr;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::process::Command;

const READ_TIMEOUT: Duration = Duration::from_secs(15);

fn binary_path() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_BIN_EXE_image-generator"))
}

/// A minimal HTTP server that answers the OpenRouter chat and images endpoints.
struct MockProvider {
    addr: SocketAddr,
    images_calls: Arc<AtomicUsize>,
    chat_calls: Arc<AtomicUsize>,
}

impl MockProvider {
    async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let images_calls = Arc::new(AtomicUsize::new(0));
        let chat_calls = Arc::new(AtomicUsize::new(0));

        let images = images_calls.clone();
        let chat = chat_calls.clone();

        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let images = images.clone();
                let chat = chat.clone();
                tokio::spawn(async move {
                    let (reader, mut writer) = socket.split();
                    let mut reader = BufReader::new(reader);
                    let mut line = String::new();
                    // Read request line.
                    if reader.read_line(&mut line).await.unwrap_or(0) == 0 {
                        return;
                    }
                    let parts: Vec<&str> = line.split_whitespace().collect();
                    let path = parts.get(1).copied().unwrap_or("/");

                    // Read headers.
                    let mut content_length = 0usize;
                    loop {
                        let mut h = String::new();
                        if reader.read_line(&mut h).await.unwrap_or(0) == 0 {
                            return;
                        }
                        let h = h.trim_end();
                        if h.is_empty() {
                            break;
                        }
                        if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") {
                            content_length = v.trim().parse().unwrap_or(0);
                        }
                    }

                    // Read body.
                    let mut body = vec![0u8; content_length];
                    if content_length > 0 {
                        use tokio::io::AsyncReadExt;
                        reader.read_exact(&mut body).await.unwrap();
                    }

                    let response = if path.contains("/images") {
                        images.fetch_add(1, Ordering::SeqCst);
                        // Return a valid 1x1 WebP image.
                        let b64 = "UklGRjwAAABXRUJQVlA4IDAAAADQAQCdASoBAAEAAUAmJaACdLoB+AADsAD+8ut//NgVzXPv9//S4P0uD9Lg/9KQAAA=";
                        json!({
                            "data": [{ "b64_json": b64 }],
                            "created": 1700000000,
                            "usage": null
                        })
                    } else {
                        chat.fetch_add(1, Ordering::SeqCst);
                        // Inspect the request body to decide which tool to call.
                        let body_str = String::from_utf8_lossy(&body);
                        let wants_listing = body_str.contains("list_directories");
                        let wants_render = body_str.contains("render_image");

                        if wants_listing {
                            // Discovery phase: first call lists, second selects.
                            if body_str.contains("\"role\":\"tool\"")
                                || body_str.contains("list_directories")
                                    && body_str.contains("candidates")
                            {
                                // This is the second discovery turn (after the
                                // tool result): select the first candidate.
                                json!({
                                    "id": "chatcmpl-test",
                                    "object": "chat.completion",
                                    "created": 1700000000,
                                    "model": "openai/gpt-4.1-mini",
                                    "choices": [
                                        {
                                            "index": 0,
                                            "message": {
                                                "role": "assistant",
                                                "content": "c0"
                                            },
                                            "finish_reason": "stop"
                                        }
                                    ],
                                    "usage": { "prompt_tokens": 10, "completion_tokens": 5, "total_tokens": 15 }
                                })
                            } else {
                                // First discovery turn: call the listing tool.
                                json!({
                                    "id": "chatcmpl-test",
                                    "object": "chat.completion",
                                    "created": 1700000000,
                                    "model": "openai/gpt-4.1-mini",
                                    "choices": [
                                        {
                                            "index": 0,
                                            "message": {
                                                "role": "assistant",
                                                "content": null,
                                                "tool_calls": [
                                                    {
                                                        "id": "call_list",
                                                        "type": "function",
                                                        "function": {
                                                            "name": "list_directories",
                                                            "arguments": "{}"
                                                        }
                                                    }
                                                ]
                                            },
                                            "finish_reason": "tool_calls"
                                        }
                                    ],
                                    "usage": { "prompt_tokens": 10, "completion_tokens": 5, "total_tokens": 15 }
                                })
                            }
                        } else if wants_render {
                            // Generation phase: first call renders, then prose.
                            if body_str.contains("\"role\":\"tool\"")
                                || body_str.contains("rendered")
                            {
                                // After the tool result: closing prose.
                                json!({
                                    "id": "chatcmpl-test",
                                    "object": "chat.completion",
                                    "created": 1700000000,
                                    "model": "openai/gpt-4.1-mini",
                                    "choices": [
                                        {
                                            "index": 0,
                                            "message": {
                                                "role": "assistant",
                                                "content": "The image was rendered successfully."
                                            },
                                            "finish_reason": "stop"
                                        }
                                    ],
                                    "usage": { "prompt_tokens": 10, "completion_tokens": 5, "total_tokens": 15 }
                                })
                            } else {
                                // First generation turn: call render_image.
                                json!({
                                    "id": "chatcmpl-test",
                                    "object": "chat.completion",
                                    "created": 1700000000,
                                    "model": "openai/gpt-4.1-mini",
                                    "choices": [
                                        {
                                            "index": 0,
                                            "message": {
                                                "role": "assistant",
                                                "content": null,
                                                "tool_calls": [
                                                    {
                                                        "id": "call_1",
                                                        "type": "function",
                                                        "function": {
                                                            "name": "render_image",
                                                            "arguments": "{\"prompt\":\"a polished hero banner, clean background\",\"filename_stem\":\"hero-marketplace\"}"
                                                        }
                                                    }
                                                ]
                                            },
                                            "finish_reason": "tool_calls"
                                        }
                                    ],
                                    "usage": { "prompt_tokens": 10, "completion_tokens": 5, "total_tokens": 15 }
                                })
                            }
                        } else {
                            // Closing prose.
                            json!({
                                "id": "chatcmpl-test",
                                "object": "chat.completion",
                                "created": 1700000000,
                                "model": "openai/gpt-4.1-mini",
                                "choices": [
                                    {
                                        "index": 0,
                                        "message": {
                                            "role": "assistant",
                                            "content": "The image was rendered successfully."
                                        },
                                        "finish_reason": "stop"
                                    }
                                ],
                                "usage": { "prompt_tokens": 10, "completion_tokens": 5, "total_tokens": 15 }
                            })
                        }
                    };

                    let body = serde_json::to_vec(&response).unwrap();
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    use tokio::io::AsyncWriteExt;
                    writer.write_all(head.as_bytes()).await.unwrap();
                    writer.write_all(&body).await.unwrap();
                });
            }
        });

        Self {
            addr,
            images_calls,
            chat_calls,
        }
    }
}

async fn send_json(
    writer: &mut (impl tokio::io::AsyncWrite + Unpin),
    value: &Value,
) -> anyhow::Result<()> {
    let mut line = serde_json::to_vec(value)?;
    line.push(b'\n');
    writer.write_all(&line).await?;
    writer.flush().await?;
    Ok(())
}

async fn read_line(
    reader: &mut BufReader<impl tokio::io::AsyncRead + Unpin>,
) -> anyhow::Result<Value> {
    let mut line = String::new();
    tokio::time::timeout(READ_TIMEOUT, reader.read_line(&mut line))
        .await
        .map_err(|_| anyhow::anyhow!("timed out waiting for a response line"))??;
    Ok(serde_json::from_str(&line)?)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mcp_end_to_end_generates_verified_image() -> anyhow::Result<()> {
    let exe = binary_path();
    assert!(exe.exists(), "binary not found at {}", exe.display());

    let provider = MockProvider::start().await;
    let images_base = format!("http://{}/api/v1/images", provider.addr);
    let thinking_base = format!("http://{}/api/v1", provider.addr);

    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().to_path_buf();

    let mut child = Command::new(&exe)
        .arg("--mcp")
        .current_dir(&root)
        .env("OPENROUTER_API_KEY", "sk-test-fake")
        .env("IMAGE_GENERATOR_IMAGES_ENDPOINT", &images_base)
        .env("IMAGE_GENERATOR_THINKING_BASE_URL", &thinking_base)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;

    let mut writer = child.stdin.take().expect("stdin");
    let stdout = child.stdout.take().expect("stdout");
    let mut reader = BufReader::new(stdout);

    // initialize
    send_json(
        &mut writer,
        &json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": { "name": "e2e-test", "version": "0.0.0" }
            }
        }),
    )
    .await?;
    let init = read_line(&mut reader).await?;
    assert_eq!(init["id"], 1);

    send_json(
        &mut writer,
        &json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
    )
    .await?;

    // Call generate-image with a folder destination.
    send_json(
        &mut writer,
        &json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {
                "name": "generate-image",
                "arguments": {
                    "prompt": "a hero banner for a marketplace",
                    "output_path": "public/images/marketing/"
                }
            }
        }),
    )
    .await?;

    let result = read_line(&mut reader).await?;
    assert_eq!(result["id"], 2, "unexpected response: {result}");

    // The result must be a structured success (not an error).
    assert!(
        result["result"]["isError"].is_null() || result["result"]["isError"] == json!(false),
        "expected success, got: {result}"
    );

    let content = &result["result"]["content"];
    let text = content[0]["text"].as_str().unwrap_or("");
    let receipt: Value = serde_json::from_str(text)?;

    assert_eq!(
        receipt["path"],
        "public/images/marketing/hero-marketplace.webp"
    );
    assert_eq!(receipt["media_type"], "image/webp");
    assert!(receipt["bytes"].as_u64().unwrap() > 0);

    // The file must actually exist and be non-empty.
    let abs = root.join("public/images/marketing/hero-marketplace.webp");
    assert!(abs.exists(), "expected file at {}", abs.display());
    assert!(std::fs::metadata(&abs).unwrap().len() > 0);

    // Exactly one images call; the agent makes one chat call for the tool
    // invocation and one for the closing prose.
    assert_eq!(provider.images_calls.load(Ordering::SeqCst), 1);
    assert_eq!(provider.chat_calls.load(Ordering::SeqCst), 2);

    drop(writer);
    let _ = child.wait().await;
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cli_end_to_end_generates_verified_image() -> anyhow::Result<()> {
    let exe = binary_path();
    assert!(exe.exists(), "binary not found at {}", exe.display());

    let provider = MockProvider::start().await;
    let images_base = format!("http://{}/api/v1/images", provider.addr);
    let thinking_base = format!("http://{}/api/v1", provider.addr);

    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().to_path_buf();

    // Use --output-dir to authorize placement explicitly.
    let output = Command::new(&exe)
        .arg("-p")
        .arg("a hero banner for a marketplace")
        .arg("--project-dir")
        .arg(&root)
        .arg("--output-dir")
        .arg("web/assets")
        .env("OPENROUTER_API_KEY", "sk-test-fake")
        .env("IMAGE_GENERATOR_IMAGES_ENDPOINT", &images_base)
        .env("IMAGE_GENERATOR_THINKING_BASE_URL", &thinking_base)
        .output()
        .await?;

    assert!(
        output.status.success(),
        "CLI failed: stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let saved_path = stdout.trim();
    assert!(!saved_path.is_empty(), "expected a saved path on stdout");

    let abs = root.join("web/assets/hero-marketplace.webp");
    assert!(abs.exists(), "expected file at {}", abs.display());
    assert!(std::fs::metadata(&abs).unwrap().len() > 0);

    assert_eq!(provider.images_calls.load(Ordering::SeqCst), 1);
    assert_eq!(provider.chat_calls.load(Ordering::SeqCst), 2);

    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cli_rejects_invalid_root_without_provider_call() -> anyhow::Result<()> {
    let exe = binary_path();
    let provider = MockProvider::start().await;
    let images_base = format!("http://{}/api/v1/images", provider.addr);
    let thinking_base = format!("http://{}/api/v1", provider.addr);

    let missing = tempfile::tempdir().unwrap().path().join("does-not-exist");

    let output = Command::new(&exe)
        .arg("-p")
        .arg("a hero")
        .arg("--project-dir")
        .arg(&missing)
        .arg("--output-dir")
        .arg("web")
        .env("OPENROUTER_API_KEY", "sk-test-fake")
        .env("IMAGE_GENERATOR_IMAGES_ENDPOINT", &images_base)
        .env("IMAGE_GENERATOR_THINKING_BASE_URL", &thinking_base)
        .output()
        .await?;

    assert!(!output.status.success(), "expected nonzero exit");
    assert_eq!(provider.images_calls.load(Ordering::SeqCst), 0);
    assert_eq!(provider.chat_calls.load(Ordering::SeqCst), 0);

    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cli_discovery_selects_existing_folder() -> anyhow::Result<()> {
    let exe = binary_path();
    let provider = MockProvider::start().await;
    let images_base = format!("http://{}/api/v1/images", provider.addr);
    let thinking_base = format!("http://{}/api/v1", provider.addr);

    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    // Create a web assets folder and unrelated build/dependency trees.
    std::fs::create_dir_all(root.join("web/assets")).unwrap();
    std::fs::create_dir_all(root.join("node_modules/pkg")).unwrap();
    std::fs::create_dir_all(root.join("dist")).unwrap();

    // Ask the agent to choose the most appropriate existing folder.
    let output = Command::new(&exe)
        .arg("-p")
        .arg("a hero banner for a marketplace in the most appropriate existing web asset folder")
        .arg("--project-dir")
        .arg(root)
        .env("OPENROUTER_API_KEY", "sk-test-fake")
        .env("IMAGE_GENERATOR_IMAGES_ENDPOINT", &images_base)
        .env("IMAGE_GENERATOR_THINKING_BASE_URL", &thinking_base)
        .output()
        .await?;

    // The mock drives discovery (list_directories -> c0) then generation
    // (render_image -> hero-marketplace). The first candidate is `web`
    // (depth-first), so the image lands there.
    assert!(
        output.status.success(),
        "CLI failed: stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );

    let abs = root.join("web/hero-marketplace.webp");
    assert!(abs.exists(), "expected file at {}", abs.display());
    assert_eq!(provider.images_calls.load(Ordering::SeqCst), 1);

    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cli_no_placement_fails_without_provider_call() -> anyhow::Result<()> {
    let exe = binary_path();
    let provider = MockProvider::start().await;
    let images_base = format!("http://{}/api/v1/images", provider.addr);
    let thinking_base = format!("http://{}/api/v1", provider.addr);

    let tmp = tempfile::tempdir().unwrap();

    // No --output-dir and no placement instruction in the prompt.
    let output = Command::new(&exe)
        .arg("-p")
        .arg("a hero banner")
        .arg("--project-dir")
        .arg(tmp.path())
        .env("OPENROUTER_API_KEY", "sk-test-fake")
        .env("IMAGE_GENERATOR_IMAGES_ENDPOINT", &images_base)
        .env("IMAGE_GENERATOR_THINKING_BASE_URL", &thinking_base)
        .output()
        .await?;

    assert!(!output.status.success(), "expected nonzero exit");
    assert_eq!(provider.images_calls.load(Ordering::SeqCst), 0);
    // A discovery-only thinking call may have occurred, but no images call.
    assert_eq!(provider.images_calls.load(Ordering::SeqCst), 0);

    Ok(())
}
