//! Process startup: resolve the project root, load config, resolve the API
//! key, and dispatch to the wizard or the MCP serve loop.
//!
//! The project root is fixed to the canonicalized startup working directory
//! exactly once. In MCP mode stdout is reserved for protocol messages; all
//! diagnostics go to stderr and never include credentials, prompts, provider
//! bodies, or image bytes.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use rmcp::ServiceExt;

use crate::agent::{self, ThinkingProvider};
use crate::cli::Mode;
use crate::config::keyring::CredentialStore;
use crate::config::{self, Settings};
use crate::mcp::{McpServer, ServerState};
use crate::openrouter::{self, Renderer};

/// Resolve the canonical project root from the startup working directory.
pub fn resolve_root() -> Result<PathBuf> {
    let cwd = std::env::current_dir().context("failed to read current working directory")?;
    cwd.canonicalize()
        .context("failed to canonicalize current working directory")
}

/// Resolve the OpenRouter API key: environment override first, then the OS
/// credential store. Never persists the environment value.
pub fn resolve_api_key(store: &dyn CredentialStore) -> Result<String> {
    if let Ok(key) = std::env::var(config::API_KEY_ENV) {
        let key = key.trim().to_owned();
        if !key.is_empty() {
            return Ok(key);
        }
    }
    store
        .get_key()
        .context("no OpenRouter API key found; run `image-generator --config` or set OPENROUTER_API_KEY")?
        .ok_or_else(|| {
            anyhow::anyhow!(
                "no OpenRouter API key found; run `image-generator --config` or set OPENROUTER_API_KEY"
            )
        })
}

/// Run the `--config` wizard and persist the result.
pub fn run_config() -> Result<()> {
    let settings = Settings::load()?;
    let store = Box::new(config::keyring::KeyringStore);
    config::run_wizard(settings, store)?;
    Ok(())
}

/// Build the MCP server state and serve over stdio.
pub async fn run_mcp() -> Result<()> {
    let root = resolve_root()?;
    let settings = Settings::load()?;
    let store = config::keyring::KeyringStore;
    let api_key = resolve_api_key(&store)?;

    let renderer: Arc<dyn Renderer> = Arc::new(openrouter::ReqwestRenderer::new(api_key.clone()));

    let thinking: Arc<dyn ThinkingProvider> = Arc::new(agent::OpenRouterThinkingProvider::new(
        api_key,
        settings.models.thinking_model.clone(),
    ));

    let state = Arc::new(ServerState {
        root,
        image_model: settings.models.image_model.clone(),
        renderer,
        thinking,
    });

    let server = McpServer { state };

    let transport = rmcp::transport::stdio();
    let service = server.serve(transport).await?;
    service.waiting().await?;
    Ok(())
}

/// Top-level dispatch.
pub async fn run(mode: Mode) -> Result<()> {
    match mode {
        Mode::Help => {
            // clap already printed help and exited 0; unreachable here.
            Ok(())
        }
        Mode::Config => run_config(),
        Mode::Mcp => run_mcp().await,
    }
}
