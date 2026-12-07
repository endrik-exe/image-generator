//! Generation coordination and the request-scoped Rig agent.
//!
//! The host builds a fresh agent per request, binds render settings and
//! overwrite policy in Rust (never in model-controlled arguments), registers
//! exactly one private `generate_image` tool, and runs the bounded tool loop.
//! The agent proposes the project-relative output path through the tool's
//! `output` argument; Rust validates and confines that path before any render
//! or write. A committed publication receipt is the only source of truth; the
//! model's closing prose is ignored.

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
pub const GENERATE_TOOL_NAME: &str = "generate_image";

/// A fully-resolved generation request from the MCP boundary.
#[derive(Debug, Clone)]
pub struct GenerationRequest {
    /// Caller's visual brief (validated for length before reaching here).
    pub brief: String,
    /// Optional caller-authorized destination. When present, the agent must
    /// use it verbatim; when absent, the agent proposes the output path.
    pub destination: Option<Destination>,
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
    #[error("the private generate tool was invoked more than once")]
    RepeatedGenerate,
}

/// Shared request-local state between the tool and the coordinator.
#[derive(Default)]
struct GenerateState {
    invocations: usize,
    receipt: Option<PublicationReceipt>,
}

/// The private generation tool. Its arguments are the enriched prompt and the
/// project-relative output path the agent proposes. Render settings and
/// overwrite policy are bound by the host; the proposed path is validated and
/// confined by Rust before any render or write.
struct GenerateImageTool {
    renderer: Arc<dyn Renderer>,
    destination: Option<Destination>,
    image_model: String,
    size: Option<String>,
    quality: Option<String>,
    overwrite: bool,
    root: PathBuf,
    state: Arc<Mutex<GenerateState>>,
    count: Arc<AtomicUsize>,
}

#[derive(Debug, Deserialize)]
struct GenerateArgs {
    prompt: String,
    output: String,
}

/// Tool error. Separately classified so the model receives actionable feedback
/// while the host keeps the real error for its own reporting.
#[derive(Debug, thiserror::Error)]
enum GenerateToolError {
    #[error("{0}")]
    Message(String),
}

impl Tool for GenerateImageTool {
    const NAME: &'static str = GENERATE_TOOL_NAME;

    type Args = GenerateArgs;
    type Output = ToolOutput;
    type Error = GenerateToolError;

    fn description(&self) -> String {
        "Generate exactly one image and save it. Provide the enriched visual \
         prompt and the project-relative output path (a filename ending in \
         .png, .jpg, .jpeg, or .webp, or a folder). You may call this tool at \
         most once."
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
                "output": {
                    "type": "string",
                    "description": "Project-relative output path: a filename ending in .png, .jpg, .jpeg, or .webp, or a folder (trailing separator or extensionless final segment)."
                }
            },
            "required": ["prompt", "output"]
        })
    }

    async fn call(
        &self,
        _ctx: &mut ToolContext,
        args: GenerateArgs,
    ) -> Result<ToolOutput, GenerateToolError> {
        // At most one authorized render per request.
        let prev = self.count.fetch_add(1, Ordering::SeqCst);
        if prev > 0 {
            return Err(GenerateToolError::Message(
                "generate_image was already invoked; refusing a second render".to_owned(),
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
                Err(GenerateToolError::Message(format!("{feedback} ({e})")))
            }
        }
    }
}

impl GenerateImageTool {
    async fn execute(&self, args: GenerateArgs) -> Result<ToolOutput, (String, String)> {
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

        // Parse and validate the agent's proposed output path. Rust authorizes
        // the final destination: a caller-bound destination constrains the
        // proposal, and a folder-only proposal is rejected because the agent
        // must supply a concrete filename.
        let proposed = workspace::parse_output_path(args.output.trim()).map_err(|e| {
            (
                format!("invalid output path: {e}"),
                format!("invalid output path: {e}"),
            )
        })?;

        let destination = match &self.destination {
            Some(bound) => match bound {
                Destination::File { .. } => {
                    if &proposed != bound {
                        return Err((
                            "output path does not match the authorized destination".to_owned(),
                            "output must match the caller-authorized filename exactly".to_owned(),
                        ));
                    }
                    proposed
                }
                Destination::Folder { rel_dir } => match &proposed {
                    Destination::File {
                        rel_dir: proposed_dir,
                        ..
                    } if proposed_dir == rel_dir => proposed,
                    _ => {
                        return Err((
                            "output path is outside the authorized folder".to_owned(),
                            "output must be a filename inside the caller-authorized folder"
                                .to_owned(),
                        ));
                    }
                },
            },
            None => match &proposed {
                Destination::File { .. } => proposed,
                Destination::Folder { .. } => {
                    return Err((
                        "folder output requires a filename".to_owned(),
                        "output must be a filename ending in .png, .jpg, .jpeg, or .webp, not a folder".to_owned(),
                    ));
                }
            },
        };

        // Resolve the final path inside the root, rejecting reparse points.
        let (rel_path, abs_path) = workspace::resolve_absolute(&self.root, &destination, None)
            .map_err(|e| (format!("unsafe destination: {e}"), e.to_string()))?;

        // Preflight a known collision before any paid provider call.
        if !self.overwrite && workspace::check_existing(&abs_path) {
            return Err((
                "destination collision".to_owned(),
                "destination already exists; use overwrite with an explicit filename".to_owned(),
            ));
        }

        let format = destination.format();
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

    /// Extra request parameters the agent must send on every turn for this
    /// model. Defaults to none; the OpenRouter provider overrides it to force
    /// `reasoning_effort: "none"` for GPT-6 models that only call function
    /// tools without reasoning.
    fn additional_params(&self) -> Option<serde_json::Value> {
        None
    }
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

    fn additional_params(&self) -> Option<serde_json::Value> {
        // GPT-6 Sol and Luna call function tools on Chat Completions only at
        // `reasoning_effort: "none"`; OpenRouter enables reasoning by default
        // for them, so without this the model never invokes the render tool.
        // The OpenRouter dialect reports `OutputCap::Legacy`, so Rig's own
        // guard does not fire and the host must set the effort itself.
        if is_gpt6_chat_tool_model(&self.model) {
            Some(serde_json::json!({ "reasoning_effort": "none" }))
        } else {
            None
        }
    }
}

/// Whether `model` is a GPT-6 model that only calls function tools on Chat
/// Completions at `reasoning_effort: "none"` (Sol and Luna). Matches the bare
/// id and dated snapshots (`<id>-YYYY-MM-DD`).
fn is_gpt6_chat_tool_model(model: &str) -> bool {
    ["gpt-6-sol", "gpt-6-luna"].iter().any(|id| {
        model
            .strip_prefix(id)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with("-20"))
    })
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
    // Reject a known collision before building the agent or calling the model
    // when the caller already authorized an explicit filename.
    if !request.overwrite
        && let Some(dest @ Destination::File { .. }) = &request.destination
    {
        let (_, abs) = workspace::resolve_absolute(&request.root, dest, None)?;
        if workspace::check_existing(&abs) {
            return Err(workspace::WorkspaceError::Collision.into());
        }
    }

    let state = Arc::new(Mutex::new(GenerateState::default()));
    let tool = GenerateImageTool {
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
    let destination_hint = match &request.destination {
        Some(Destination::File {
            rel_dir, file_name, ..
        }) => {
            let mut p = rel_dir.clone();
            p.push(file_name);
            format!(
                "\nThe caller authorized this exact output path; pass it verbatim as `output`: {}",
                p.to_string_lossy()
            )
        }
        Some(Destination::Folder { rel_dir }) => format!(
            "\nThe caller authorized this output folder; propose a filename under it and pass the full path as `output`: {}",
            rel_dir.to_string_lossy()
        ),
        None => String::new(),
    };

    let mut builder = AgentBuilder::new(model).preamble(preamble()).tool(tool);
    if let Some(params) = thinking.additional_params() {
        builder = builder.additional_params(params);
    }
    let agent = builder.build();

    let user_prompt = format!(
        "Enrich this visual brief, then generate the image exactly once. \
         Choose a project-relative output path (a filename ending in .png, \
         .jpg, .jpeg, or .webp) and pass it as the `output` argument.{destination_hint}\n\nBrief:\n{brief}"
    );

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

fn preamble() -> String {
    format!(
        "You enrich frontend image briefs into a visual prompt for an image \
         model, then generate the result.\n\
         - Preserve the requested subject, use case, visual identity, \
           composition, and any explicit text or negative constraints.\n\
         - Add useful detail where the brief leaves room: lighting, framing, \
           contrast, a clean background, or negative space for an overlay.\n\
         - Do not invent new requirements or substitute a different design.\n\
         - Call only the {GENERATE_TOOL_NAME} tool, exactly once, with the \
           enriched prompt and a project-relative `output` path (a filename \
           ending in .png, .jpg, .jpeg, or .webp).\n\
         - You have no filesystem, shell, or network access and must not \
           request or reveal secrets. The host validates and confines the \
           output path and controls permissions and render options."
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
        params: Option<serde_json::Value>,
    }

    impl MockThinking {
        fn new(model: MockCompletionModel) -> Self {
            Self {
                model,
                params: None,
            }
        }

        fn with_params(model: MockCompletionModel, params: serde_json::Value) -> Self {
            Self {
                model,
                params: Some(params),
            }
        }
    }

    impl ThinkingProvider for MockThinking {
        fn model(&self) -> Result<rig::DynModel<rig::operation::Completion>, CoordinatorError> {
            Ok(self.model.clone().erase())
        }

        fn additional_params(&self) -> Option<serde_json::Value> {
            self.params.clone()
        }
    }

    fn file_request(root: PathBuf) -> GenerationRequest {
        GenerationRequest {
            brief: "a hero banner for a marketplace".to_owned(),
            destination: Some(Destination::File {
                rel_dir: PathBuf::from("public/images"),
                file_name: "Hero.PNG".to_owned(),
                ext: "png".to_owned(),
            }),
            overwrite: false,
            image_model: crate::config::DEFAULT_IMAGE_MODEL.to_owned(),
            size: None,
            quality: None,
            root,
        }
    }

    fn agent_chooses_request(root: PathBuf) -> GenerationRequest {
        GenerationRequest {
            brief: "a hero banner for a marketplace".to_owned(),
            destination: None,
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

        // The agent's first turn calls generate_image; the second is prose.
        let model = MockCompletionModel::from_turns([
            MockTurn::tool_call(
                "call_1",
                GENERATE_TOOL_NAME,
                serde_json::json!({
                    "prompt": "a polished hero banner, clean background",
                    "output": "public/images/Hero.PNG"
                }),
            ),
            MockTurn::text("The image was generated."),
        ]);
        let thinking = MockThinking::new(model);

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
    async fn agent_chooses_output_path_and_publishes() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_path_buf();

        let model = MockCompletionModel::from_turns([
            MockTurn::tool_call(
                "call_1",
                GENERATE_TOOL_NAME,
                serde_json::json!({
                    "prompt": "a polished hero banner, clean background",
                    "output": "assets/hero-marketplace.webp"
                }),
            ),
            MockTurn::text("done"),
        ]);
        let thinking = MockThinking::new(model);

        let renderer = Arc::new(FakeRenderer::new(vec![Ok(receipt_webp())]));

        let receipt = run_generation(&thinking, renderer, agent_chooses_request(root.clone()))
            .await
            .unwrap();

        assert_eq!(receipt.path, "assets/hero-marketplace.webp");
        let abs = root.join("assets/hero-marketplace.webp");
        assert!(abs.exists());
    }

    #[tokio::test]
    async fn agent_proposed_folder_path_is_rejected_before_render() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_path_buf();

        // A folder `output` (no filename) cannot specify the final file, so the
        // tool rejects it before any render happens.
        let model = MockCompletionModel::from_turns([
            MockTurn::tool_call(
                "call_1",
                GENERATE_TOOL_NAME,
                serde_json::json!({
                    "prompt": "a polished hero banner",
                    "output": "assets"
                }),
            ),
            MockTurn::text("done"),
        ]);
        let thinking = MockThinking::new(model);

        let renderer = Arc::new(FakeRenderer::new(vec![]));

        let err = run_generation(&thinking, renderer, agent_chooses_request(root))
            .await
            .unwrap_err();
        assert!(matches!(err, CoordinatorError::NoReceipt));
    }

    #[tokio::test]
    async fn no_render_call_yields_no_receipt() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_path_buf();

        // The model never calls the tool; it only returns prose.
        let model = MockCompletionModel::from_turns([MockTurn::text("I have nothing to render.")]);
        let thinking = MockThinking::new(model);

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
                GENERATE_TOOL_NAME,
                serde_json::json!({
                    "prompt": "a polished hero banner",
                    "output": "public/images/hero.jpg"
                }),
            ),
            MockTurn::text("done"),
        ]);
        let thinking = MockThinking::new(model);

        let renderer = Arc::new(FakeRenderer::new(vec![Ok(receipt_jpeg())]));

        let request = GenerationRequest {
            brief: "a hero banner".to_owned(),
            destination: Some(Destination::File {
                rel_dir: PathBuf::from("public/images"),
                file_name: "hero.jpg".to_owned(),
                ext: "jpg".to_owned(),
            }),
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

    #[test]
    fn gpt6_chat_tool_models_are_detected() {
        assert!(is_gpt6_chat_tool_model("gpt-6-luna"));
        assert!(is_gpt6_chat_tool_model("gpt-6-sol"));
        assert!(is_gpt6_chat_tool_model("gpt-6-luna-20260922"));
        assert!(is_gpt6_chat_tool_model("gpt-6-sol-20260922"));
        assert!(!is_gpt6_chat_tool_model("gpt-6-astra"));
        assert!(!is_gpt6_chat_tool_model("gpt-6.1-sol"));
        assert!(!is_gpt6_chat_tool_model("gpt-4.1-mini"));
        assert!(!is_gpt6_chat_tool_model("gpt-6-lunatic"));
    }

    #[test]
    fn openrouter_provider_forces_effort_none_for_gpt6() {
        let provider =
            OpenRouterThinkingProvider::new("sk-test".to_owned(), "gpt-6-luna".to_owned());
        assert_eq!(
            provider.additional_params(),
            Some(serde_json::json!({ "reasoning_effort": "none" }))
        );

        let provider =
            OpenRouterThinkingProvider::new("sk-test".to_owned(), "gpt-4.1-mini".to_owned());
        assert_eq!(provider.additional_params(), None);
    }

    #[tokio::test]
    async fn additional_params_are_forwarded_to_the_agent() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_path_buf();

        let model = MockCompletionModel::from_turns([
            MockTurn::tool_call(
                "call_1",
                GENERATE_TOOL_NAME,
                serde_json::json!({
                    "prompt": "a polished hero banner",
                    "output": "public/images/Hero.PNG"
                }),
            ),
            MockTurn::text("done"),
        ]);
        let thinking =
            MockThinking::with_params(model, serde_json::json!({ "reasoning_effort": "none" }));

        let renderer = Arc::new(FakeRenderer::new(vec![Ok(receipt_png())]));

        let receipt = run_generation(&thinking, renderer, file_request(root.clone()))
            .await
            .unwrap();
        assert_eq!(receipt.path, "public/images/Hero.PNG");
        assert!(root.join("public/images/Hero.PNG").exists());
    }
}
