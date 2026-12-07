//! Per-user settings, credential storage, and the interactive setup wizard.
//!
//! Non-secret model defaults live under `~/.image-generator/`; the OpenRouter
//! key lives in the OS credential store. This module has no MCP dependency.

pub mod keyring;
pub mod settings;
pub mod wizard;

pub use settings::{ModelSettings, Settings};
pub use wizard::run_wizard;

/// The built-in tool-capable thinking model (OpenRouter chat model).
pub const DEFAULT_THINKING_MODEL: &str = "deepseek/deepseek-v4.1-flash-1017";

/// The built-in image generation model.
pub const DEFAULT_IMAGE_MODEL: &str = "openai/gpt-image-2";

/// Name of the environment variable that, when nonblank, overrides the stored
/// API key at serving time only. Never persisted by the wizard.
pub const API_KEY_ENV: &str = "OPENROUTER_API_KEY";

/// Service name for the keyring entry. Kept stable so upgrades keep the key.
pub const CREDENTIAL_SERVICE: &str = "image-generator";

/// Username within the credential entry (the secret is the OpenRouter key).
pub const CREDENTIAL_USER: &str = "openrouter";
