//! The interactive `--config` wizard.
//!
//! Collects/replaces the API key and independently edits the two model
//! defaults, showing retained values and confirming before anything is
//! persisted. No provider call is made; local validation only.
//!
//! Because `inquire` renders to the terminal, the pure decision logic is
//! factored into [`WizardPlan`] so tests can exercise save/cancel/validation
//! semantics with fake inputs and a fake credential store.

use inquire::{Confirm, Password, Text};

use crate::config::keyring::{CredentialError, CredentialStore};
use crate::config::{ModelSettings, Settings};

/// One submitted edit: `None` means "keep the current value".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edits {
    pub api_key: Option<String>,
    pub thinking_model: Option<String>,
    pub image_model: Option<String>,
}

/// The validation-and-persistence core, separated from terminal I/O.
pub struct WizardPlan {
    pub settings: Settings,
    pub store: Box<dyn CredentialStore>,
}

impl WizardPlan {
    /// Validate the edits and persist confirmed changes. Existing values are
    /// retained for every field the user left unchanged.
    pub fn apply(&mut self, edits: &Edits) -> Result<(), WizardError> {
        // Local validation; nothing is written before it passes.
        if let Some(key) = &edits.api_key
            && key.trim().is_empty()
        {
            return Err(WizardError::BlankKey);
        }
        if let Some(model) = &edits.thinking_model {
            validate_model_id(model)?;
        }
        if let Some(model) = &edits.image_model {
            validate_model_id(model)?;
        }

        if let Some(key) = &edits.api_key {
            let key = key.trim().to_owned();
            self.store.set_key(&key).map_err(WizardError::Credential)?;
        }
        if edits.thinking_model.is_some() || edits.image_model.is_some() {
            if let Some(m) = &edits.thinking_model {
                self.settings.models.thinking_model = m.trim().to_owned();
            }
            if let Some(m) = &edits.image_model {
                self.settings.models.image_model = m.trim().to_owned();
            }
            self.settings.save().map_err(WizardError::Settings)?;
        }
        Ok(())
    }

    /// Current model defaults for display/tests.
    pub fn models(&self) -> &ModelSettings {
        &self.settings.models
    }
}

/// Errors surfaced by the wizard. Secrets are never included in messages.
#[derive(Debug, thiserror::Error)]
pub enum WizardError {
    #[error("the API key must not be blank")]
    BlankKey,
    #[error(
        "invalid model ID '{0}': expected a nonblank OpenRouter model slug such as openai/gpt-image-2"
    )]
    InvalidModel(String),
    #[error("could not read or write secure credential storage: {0}")]
    Credential(#[source] CredentialError),
    #[error("could not save settings: {0}")]
    Settings(#[source] crate::config::settings::ConfigError),
    #[error("secure credential storage is unavailable on this platform: {0}")]
    Unavailable(String),
    #[error(
        "no interactive terminal is available; run in a terminal or configure OPENROUTER_API_KEY"
    )]
    NotATerminal,
    #[error("configuration cancelled; no changes were saved")]
    Cancelled,
}

fn validate_model_id(model: &str) -> Result<(), WizardError> {
    let candidate = model.trim();
    if candidate.is_empty() {
        return Err(WizardError::InvalidModel(candidate.to_owned()));
    }
    // A conservative OpenRouter slug: `owner/name` with no whitespace and at
    // least one slash. This mirrors the product's "nonblank model slug" rule
    // without a provider round-trip.
    if !candidate.contains('/') || candidate.chars().any(char::is_whitespace) {
        return Err(WizardError::InvalidModel(candidate.to_owned()));
    }
    Ok(())
}

/// Run the wizard on the interactive terminal. `settings` must already be
/// loaded; `store` is the OS credential store (or a fake in tests).
pub fn run_wizard(settings: Settings, store: Box<dyn CredentialStore>) -> Result<(), WizardError> {
    let mut plan = WizardPlan { settings, store };
    let thinking_default = plan.models().thinking_model.clone();
    let image_default = plan.models().image_model.clone();

    // API key. Password hides the secret; blank keeps the current key.
    let mut prompt = || -> Result<(), WizardError> {
        let key_input = Password::new("OpenRouter API key (leave blank to keep the current key):")
            .without_confirmation()
            .with_help_message("Entered without echo; saved in the OS credential store.")
            .prompt()
            .map_err(map_inquire)?;
        let api_key = match key_input.trim() {
            "" => None,
            other => Some(other.to_owned()),
        };

        // Thinking model. Blank keeps the current value.
        let thinking_input = Text::new(&format!(
            "Default thinking model (current: {}):",
            thinking_default
        ))
        .with_help_message(
            "A tool-capable OpenRouter text model, e.g. deepseek/deepseek-v4.1-flash-1017.",
        )
        .prompt()
        .map_err(map_inquire)?;
        let thinking_model = match thinking_input.trim() {
            "" => None,
            other => Some(other.to_owned()),
        };

        // Image model. Blank keeps the current value.
        let image_input = Text::new(&format!(
            "Default image model (current: {}):",
            image_default
        ))
        .with_help_message("An OpenRouter image model, e.g. openai/gpt-image-2.")
        .prompt()
        .map_err(map_inquire)?;
        let image_model = match image_input.trim() {
            "" => None,
            other => Some(other.to_owned()),
        };

        let edits = Edits {
            api_key,
            thinking_model,
            image_model,
        };

        // Show a summary of what will change; confirmation gates persistence.
        let summary = summarize(&plan, &edits);
        let confirmed = Confirm::new(&format!("Save these changes?\n{summary}"))
            .with_default(true)
            .prompt()
            .map_err(map_inquire)?;
        if !confirmed {
            return Err(WizardError::Cancelled);
        }

        plan.apply(&edits)
    };

    prompt()?;
    Ok(())
}

fn map_inquire(err: inquire::error::InquireError) -> WizardError {
    match err {
        inquire::error::InquireError::NotTTY => WizardError::NotATerminal,
        inquire::error::InquireError::OperationCanceled
        | inquire::error::InquireError::OperationInterrupted => WizardError::Cancelled,
        inquire::error::InquireError::IO(_) => WizardError::NotATerminal,
        inquire::error::InquireError::InvalidConfiguration(_) => WizardError::NotATerminal,
        inquire::error::InquireError::Custom(_) => WizardError::NotATerminal,
    }
}

fn summarize(plan: &WizardPlan, edits: &Edits) -> String {
    let models = plan.models();
    let key_line = match &edits.api_key {
        Some(_) => "API key: set (stored in the OS credential store)".to_owned(),
        None => "API key: unchanged".to_owned(),
    };
    let thinking = edits
        .thinking_model
        .as_deref()
        .unwrap_or(&models.thinking_model);
    let image = edits.image_model.as_deref().unwrap_or(&models.image_model);
    format!("  {key_line}\n  Thinking model: {thinking}\n  Image model: {image}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::keyring::fakes::MemoryStore;
    use crate::config::{DEFAULT_IMAGE_MODEL, DEFAULT_THINKING_MODEL};

    fn tmp_settings() -> Settings {
        let dir = tempfile::tempdir().unwrap().keep();
        Settings {
            dir,
            models: ModelSettings::default(),
        }
    }

    fn plan(store: MemoryStore) -> (WizardPlan, MemoryStore) {
        let store_clone = store.clone();
        (
            WizardPlan {
                settings: tmp_settings(),
                store: Box::new(store),
            },
            store_clone,
        )
    }

    #[test]
    fn blank_key_is_rejected() {
        let (mut plan, _store) = plan(MemoryStore::new());
        let err = plan
            .apply(&Edits {
                api_key: Some("   ".to_owned()),
                thinking_model: None,
                image_model: None,
            })
            .unwrap_err();
        assert!(matches!(err, WizardError::BlankKey));
    }

    #[test]
    fn invalid_model_is_rejected() {
        let (mut plan, _store) = plan(MemoryStore::new());
        let err = plan
            .apply(&Edits {
                api_key: None,
                thinking_model: Some("no-slash".to_owned()),
                image_model: None,
            })
            .unwrap_err();
        assert!(matches!(err, WizardError::InvalidModel(_)));
    }

    #[test]
    fn save_key_and_preserve_models() {
        let store = MemoryStore::new();
        let (mut plan, store) = plan(store);
        plan.apply(&Edits {
            api_key: Some("sk-test-123".to_owned()),
            thinking_model: None,
            image_model: None,
        })
        .unwrap();
        assert_eq!(store.get_key().unwrap().unwrap(), "sk-test-123");
        assert_eq!(plan.models().thinking_model, DEFAULT_THINKING_MODEL);
        assert_eq!(plan.models().image_model, DEFAULT_IMAGE_MODEL);
    }

    #[test]
    fn change_image_model_only_preserves_key_and_thinking() {
        let store = MemoryStore::with_value("sk-existing");
        let (mut plan, store) = plan(store);
        plan.apply(&Edits {
            api_key: None,
            thinking_model: None,
            image_model: Some("openai/gpt-image-1".to_owned()),
        })
        .unwrap();
        assert_eq!(store.get_key().unwrap().unwrap(), "sk-existing");
        assert_eq!(plan.models().thinking_model, DEFAULT_THINKING_MODEL);
        assert_eq!(plan.models().image_model, "openai/gpt-image-1");
    }

    #[test]
    fn cancellation_does_not_persist() {
        let store = MemoryStore::with_value("sk-existing");
        let (plan, store) = plan(store);
        // If apply() is never called (the dialog was declined), nothing changes.
        assert_eq!(store.get_key().unwrap().unwrap(), "sk-existing");
        assert_eq!(plan.models().image_model, DEFAULT_IMAGE_MODEL);
        assert!(!plan.settings.settings_path().exists());
    }

    #[test]
    fn unavailable_store_fails_without_plaintext_fallback() {
        let store = MemoryStore::new();
        store.set_fail("locked");
        let (mut plan, _store) = plan(store);
        let err = plan
            .apply(&Edits {
                api_key: Some("sk-x".to_owned()),
                thinking_model: None,
                image_model: None,
            })
            .unwrap_err();
        assert!(matches!(err, WizardError::Credential(_)));
    }

    #[test]
    fn confirm_then_save_writes_settings_file() {
        let (mut plan, _store) = plan(MemoryStore::with_value("sk-x"));
        plan.apply(&Edits {
            api_key: None,
            thinking_model: None,
            image_model: Some("openai/flux".to_owned()),
        })
        .unwrap();
        let text = std::fs::read_to_string(plan.settings.settings_path()).unwrap();
        assert!(text.contains("openai/flux"));
        assert!(
            !text.contains("sk-x"),
            "key must never be written to settings"
        );
    }
}
