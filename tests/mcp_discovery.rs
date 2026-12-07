//! Subprocess integration test: spawn the real binary over stdio, complete the
//! MCP initialization handshake, and verify tool discovery exposes exactly
//! `generate-image` (never the private `generate_image` tool).
//!
//! No provider call is made: the test only exercises discovery and the
//! protocol boundary. A fake `OPENROUTER_API_KEY` satisfies startup.

use std::process::Stdio;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

const READ_TIMEOUT: Duration = Duration::from_secs(10);

fn binary_path() -> std::path::PathBuf {
    // Cargo sets CARGO_BIN_EXE_<name> for integration tests to the built binary.
    std::path::PathBuf::from(env!("CARGO_BIN_EXE_image-generator"))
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
async fn discovery_exposes_only_generate_image() -> anyhow::Result<()> {
    let exe = binary_path();
    assert!(exe.exists(), "binary not found at {}", exe.display());

    let mut child = Command::new(&exe)
        .arg("--mcp")
        .env("OPENROUTER_API_KEY", "sk-test-fake")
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
                "clientInfo": { "name": "integration-test", "version": "0.0.0" }
            }
        }),
    )
    .await?;
    let init = read_line(&mut reader).await?;
    assert_eq!(init["id"], 1, "initialize response id mismatch: {init}");

    // notifications/initialized
    send_json(
        &mut writer,
        &json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
    )
    .await?;

    // tools/list
    send_json(
        &mut writer,
        &json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {} }),
    )
    .await?;
    let list = read_line(&mut reader).await?;

    let tools = list["result"]["tools"]
        .as_array()
        .expect("tools/list result should contain a tools array");
    let names: Vec<&str> = tools
        .iter()
        .map(|t| t["name"].as_str().expect("tool name"))
        .collect();

    assert_eq!(
        names,
        vec!["generate-image"],
        "unexpected tool set: {names:?}"
    );

    // The private generate_image tool must never be advertised.
    assert!(!names.contains(&"generate_image"));

    drop(writer);
    let _ = child.wait().await;
    Ok(())
}
