//! Process startup: resolve the project root, load config, resolve the API
//! key, and dispatch to the wizard, the MCP serve loop, one-shot generation,
//! or the skill installer.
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
use crate::cli::{Cli, Mode};
use crate::config::keyring::CredentialStore;
use crate::config::{self, Settings};
use crate::mcp::{McpServer, ServerState};
use crate::openrouter::{self, Renderer};
use crate::skill;
use crate::workspace::{self, Destination};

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

/// Run the `--add-skill` installer and print the outcome.
pub fn run_add_skill() -> Result<()> {
    let root = resolve_root()?;
    match skill::install_skill(&root) {
        Ok(skill::SkillInstallOutcome::Installed { path }) => {
            println!("installed skill at {}", path.display());
            Ok(())
        }
        Ok(skill::SkillInstallOutcome::AlreadyInstalled { path }) => {
            println!("skill already installed at {}", path.display());
            Ok(())
        }
        Ok(skill::SkillInstallOutcome::Upgraded { path, from, to }) => {
            println!(
                "upgraded skill at {} from {} to {}",
                path.display(),
                from,
                to
            );
            Ok(())
        }
        Err(e) => Err(anyhow::anyhow!(e.to_string())),
    }
}

/// Resolve the project root for one-shot generation: `--project-dir` if given
/// (must be an existing directory), otherwise the startup working directory.
fn resolve_project_root(cli: &Cli) -> Result<PathBuf> {
    match &cli.project_dir {
        Some(dir) => {
            let meta = std::fs::metadata(dir)
                .with_context(|| format!("invalid project directory: {}", dir.display()))?;
            if !meta.is_dir() {
                anyhow::bail!("project directory is not a directory: {}", dir.display());
            }
            dir.canonicalize().with_context(|| {
                format!(
                    "failed to canonicalize project directory: {}",
                    dir.display()
                )
            })
        }
        None => resolve_root(),
    }
}

/// Resolve the caller-authorized destination for one-shot generation.
///
/// An explicit `--output-dir` wins and is bound as a folder the agent must
/// place a filename under. Without it, the agent proposes the full
/// project-relative output path itself; Rust still validates and confines it.
fn resolve_destination(cli: &Cli) -> Result<Option<Destination>> {
    match &cli.output_dir {
        Some(out) => {
            let raw = out.to_string_lossy().into_owned();
            let dest = workspace::parse_output_path(&raw)
                .map_err(|e| anyhow::anyhow!("invalid --output-dir: {e}"))?;
            match dest {
                Destination::Folder { rel_dir } => Ok(Some(Destination::Folder { rel_dir })),
                Destination::File { .. } => {
                    anyhow::bail!("--output-dir must be a directory, not a filename")
                }
            }
        }
        None => Ok(None),
    }
}

/// Run one-shot generation without starting MCP.
pub async fn run_generate(cli: &Cli) -> Result<()> {
    let root = resolve_project_root(cli)?;
    let settings = Settings::load()?;
    let store = config::keyring::KeyringStore;
    let api_key = resolve_api_key(&store)?;

    let renderer: Arc<dyn Renderer> = Arc::new(openrouter::ReqwestRenderer::new(api_key.clone()));
    let thinking: Arc<dyn ThinkingProvider> = Arc::new(agent::OpenRouterThinkingProvider::new(
        api_key,
        settings.models.thinking_model.clone(),
    ));

    // Resolve any caller-authorized destination before provider work. Without
    // one, the agent proposes the output path and Rust authorizes it.
    let destination = resolve_destination(cli)?;

    let brief = cli.prompt.as_deref().expect("prompt present").to_owned();
    let request = agent::GenerationRequest {
        brief,
        destination,
        overwrite: false,
        image_model: settings.models.image_model.clone(),
        size: None,
        quality: None,
        root: root.clone(),
    };

    let receipt = agent::run_generation(thinking.as_ref(), renderer, request).await?;

    // Print the verified saved path to stdout and exit zero.
    println!("{}", receipt.absolute_path);
    Ok(())
}

/// Top-level dispatch.
pub async fn run(cli: Cli) -> Result<()> {
    let mode = cli.selected_mode();
    match mode {
        Mode::Help => {
            // clap already printed help and exited 0; unreachable here.
            Ok(())
        }
        Mode::Config => run_config(),
        Mode::Mcp => run_mcp().await,
        Mode::AddSkill => run_add_skill(),
        Mode::Generate => run_generate(&cli).await,
    }
}
