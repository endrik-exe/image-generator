//! RMCP stdio server: exactly one public tool (`generate-image`).
//!
//! The private `generate_image` Rig tool is registered only inside the agent
//! runtime and is never exposed through MCP discovery. Handlers stay thin:
//! validation, agent orchestration, provider I/O, and publication all live in
//! their owning modules.

use std::path::PathBuf;
use std::sync::Arc;

use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock};
use rmcp::{tool, tool_router};
use serde::Deserialize;

use crate::agent::{self, ThinkingProvider};
use crate::openrouter::{self, Renderer};
use crate::workspace;

/// User-visible title for the public tool.
pub const TOOL_TITLE: &str = "Generate and Store an Image";

/// Validated public request parameters.
#[derive(Debug, Deserialize, rmcp::schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub struct GenerateImageParams {
    #[schemars(
        description = "Detailed text description of the image to generate (at most 32000 characters)."
    )]
    prompt: String,
    #[schemars(
        description = "Project-relative destination: a filename (.png/.jpg/.jpeg/.webp) or a folder (trailing separator or extensionless final segment)."
    )]
    output_path: String,
    #[schemars(description = "Optional OpenRouter image model override (at most 255 characters).")]
    #[serde(default)]
    model: Option<String>,
    #[schemars(
        description = "Optional requested size (at most 50 characters). Provider support varies."
    )]
    #[serde(default)]
    size: Option<String>,
    #[schemars(
        description = "Optional quality: auto, low, medium, high, xhigh, or max. Provider support varies."
    )]
    #[serde(default)]
    quality: Option<String>,
    #[schemars(
        description = "Whether an existing explicit filename may be replaced. Defaults to false."
    )]
    #[serde(default)]
    overwrite: Option<bool>,
}

#[derive(Debug, thiserror::Error)]
pub enum ValidationError {
    #[error("'prompt' is required and must be a nonblank string of at most 32000 characters")]
    Prompt,
    #[error("'output_path' is required and must be a nonblank string of at most 1024 characters")]
    OutputPathRequired,
    #[error("'output_path' is too long (maximum 1024 characters)")]
    OutputPathTooLong,
    #[error("'model' must be a nonblank string of at most 255 characters")]
    Model,
    #[error("'size' must be a nonblank string of at most 50 characters")]
    Size,
    #[error("'quality' must be one of: auto, low, medium, high, xhigh, max")]
    Quality,
    #[error("invalid output_path: {0}")]
    Destination(#[from] workspace::WorkspaceError),
    #[error(
        "folder-only output cannot be combined with overwrite: true; supply an explicit filename"
    )]
    FolderOverwrite,
}

/// The resolved, validated fields the coordinator consumes.
pub struct ValidatedRequest {
    pub brief: String,
    pub destination: workspace::Destination,
    pub overwrite: bool,
    pub image_model: Option<String>,
    pub size: Option<String>,
    pub quality: Option<String>,
}

impl GenerateImageParams {
    /// Validate schema-level constraints and parse the destination. Returns a
    /// caller-visible error without touching the agent, provider, or FS.
    pub fn validate(self) -> Result<ValidatedRequest, ValidationError> {
        let prompt = self.prompt;
        if prompt.trim().is_empty() {
            return Err(ValidationError::Prompt);
        }
        if prompt.chars().count() > 32_000 {
            return Err(ValidationError::Prompt);
        }

        let output_path = self.output_path;
        if output_path.trim().is_empty() {
            return Err(ValidationError::OutputPathRequired);
        }
        if output_path.chars().count() > 1024 {
            return Err(ValidationError::OutputPathTooLong);
        }

        if let Some(model) = &self.model
            && (model.trim().is_empty() || model.chars().count() > 255)
        {
            return Err(ValidationError::Model);
        }
        if let Some(size) = &self.size
            && (size.trim().is_empty() || size.chars().count() > 50)
        {
            return Err(ValidationError::Size);
        }
        if let Some(quality) = &self.quality {
            let q = quality.trim();
            if q.is_empty() || !openrouter::QUALITIES.contains(&q) {
                return Err(ValidationError::Quality);
            }
        }

        // Destination parsing (throws off before any agent/provider work).
        let destination = workspace::parse_output_path(&output_path)?;

        // Folder-only + overwrite is a validation failure.
        let overwrite = self.overwrite.unwrap_or(false);
        if overwrite && matches!(destination, workspace::Destination::Folder { .. }) {
            return Err(ValidationError::FolderOverwrite);
        }

        Ok(ValidatedRequest {
            brief: prompt,
            destination,
            overwrite,
            image_model: self.model.map(|m| m.trim().to_owned()),
            size: self.size.map(|s| s.trim().to_owned()),
            quality: self.quality.map(|q| q.trim().to_owned()),
        })
    }
}

/// The shared server state: effective config, root, and provider deps.
#[derive(Clone)]
pub struct ServerState {
    pub root: PathBuf,
    pub image_model: String,
    pub renderer: Arc<dyn Renderer>,
    pub thinking: Arc<dyn ThinkingProvider>,
}

/// The RMCP tool handler. This struct is the `S` in `ToolRouter<S>`.
#[derive(Clone)]
pub struct McpServer {
    pub state: Arc<ServerState>,
}

#[tool_router(server_handler)]
impl McpServer {
    #[tool(
        name = "generate-image",
        description = "Generate one image with an external service and write it to a project-relative destination. Uses the OpenRouter Images API; returns the saved image's verified metadata.",
        annotations(
            title = "Generate and Store an Image",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = true
        )
    )]
    async fn generate_image(
        &self,
        Parameters(params): Parameters<GenerateImageParams>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let validated = match params.validate() {
            Ok(v) => v,
            Err(e) => {
                return Ok(CallToolResult::error(vec![ContentBlock::text(
                    e.to_string(),
                )]));
            }
        };

        let image_model = validated
            .image_model
            .clone()
            .unwrap_or_else(|| self.state.image_model.clone());

        let request = agent::GenerationRequest {
            brief: validated.brief,
            destination: Some(validated.destination),
            overwrite: validated.overwrite,
            image_model,
            size: validated.size,
            quality: validated.quality,
            root: self.state.root.clone(),
        };

        let result = agent::run_generation(
            self.state.thinking.as_ref(),
            self.state.renderer.clone(),
            request,
        )
        .await;

        match result {
            Ok(receipt) => {
                let json = serde_json::json!({
                    "path": receipt.path,
                    "absolute_path": receipt.absolute_path,
                    "model": receipt.model,
                    "media_type": receipt.media_type,
                    "bytes": receipt.bytes,
                    "created": receipt.created,
                    "usage": receipt.usage,
                    "prompt": receipt.prompt,
                    "requested_size": receipt.requested_size,
                });
                Ok(CallToolResult::structured(json))
            }
            Err(e) => Ok(CallToolResult::error(vec![ContentBlock::text(
                e.to_string(),
            )])),
        }
    }
}

/// Exposed for the startup module: serve the server over stdio.
#[allow(unused)]
pub fn get_info() -> &'static str {
    "image-generator"
}
