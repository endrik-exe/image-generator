//! Per-user model defaults persisted outside the client project.
//!
//! The configuration file is a small JSON document; it must never contain the
//! API key. The home directory is resolved with a platform-aware helper and a
//! failure is an error rather than a silent fallback to the project directory.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{DEFAULT_IMAGE_MODEL, DEFAULT_THINKING_MODEL};

/// Name of the per-user directory under the home directory.
pub const CONFIG_DIR_NAME: &str = ".image-generator";

/// Name of the settings file inside the configuration directory.
pub const SETTINGS_FILE_NAME: &str = "config.json";

/// Non-secret, per-user settings shared across projects.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ModelSettings {
    /// OpenRouter text model used by the embedded agent for delegation.
    pub thinking_model: String,
    /// Default OpenRouter image model.
    pub image_model: String,
}

impl Default for ModelSettings {
    fn default() -> Self {
        Self {
            thinking_model: DEFAULT_THINKING_MODEL.to_owned(),
            image_model: DEFAULT_IMAGE_MODEL.to_owned(),
        }
    }
}

/// The settings file loaded from, and saved to, `~/.image-generator/config.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub dir: PathBuf,
    pub models: ModelSettings,
}

impl Settings {
    /// Resolve the configuration directory path without creating it.
    pub fn config_dir() -> Result<PathBuf, ConfigError> {
        let home = dirs::home_dir().ok_or(ConfigError::NoHome)?;
        Ok(home.join(CONFIG_DIR_NAME))
    }

    /// Load settings from the standard location. A missing file yields the
    /// defaults (and no directory is created).
    pub fn load() -> Result<Self, ConfigError> {
        let dir = Self::config_dir()?;
        let models = Self::read_models(&dir)?;
        Ok(Self { dir, models })
    }

    fn read_models(dir: &Path) -> Result<ModelSettings, ConfigError> {
        let path = dir.join(SETTINGS_FILE_NAME);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(ModelSettings::default());
            }
            Err(e) => {
                return Err(ConfigError::Read {
                    path,
                    detail: e.to_string(),
                });
            }
        };

        let mut models: ModelSettings =
            serde_json::from_str(&text).map_err(|e| ConfigError::Parse {
                path: path.clone(),
                detail: e.to_string(),
            })?;

        // Apply defaults for any field a hand-edited file omitted.
        if models.thinking_model.trim().is_empty() {
            models.thinking_model = DEFAULT_THINKING_MODEL.to_owned();
        }
        if models.image_model.trim().is_empty() {
            models.image_model = DEFAULT_IMAGE_MODEL.to_owned();
        }
        Ok(models)
    }

    /// Persist model settings, creating the configuration directory as needed.
    /// Callers guarantee this runs only after the user confirmed the changes.
    pub fn save(&self) -> Result<(), ConfigError> {
        std::fs::create_dir_all(&self.dir).map_err(|e| ConfigError::Write {
            path: self.dir.clone(),
            detail: e.to_string(),
        })?;
        let path = self.dir.join(SETTINGS_FILE_NAME);
        let text = serde_json::to_string_pretty(&self.models).map_err(|e| ConfigError::Parse {
            path: path.clone(),
            detail: e.to_string(),
        })?;

        // Atomic write: stage next to the target then rename over it so a
        // crash cannot leave a truncated settings file.
        let tmp = self.dir.join(format!(".{SETTINGS_FILE_NAME}.tmp"));
        std::fs::write(&tmp, text).map_err(|e| ConfigError::Write {
            path: tmp.clone(),
            detail: e.to_string(),
        })?;
        std::fs::rename(&tmp, &path).map_err(|e| ConfigError::Write {
            path,
            detail: e.to_string(),
        })
    }

    /// Paths used by tests and diagnostics (never the project directory).
    pub fn settings_path(&self) -> PathBuf {
        self.dir.join(SETTINGS_FILE_NAME)
    }
}

/// Errors raised while resolving or persisting settings.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("could not resolve the current user's home directory")]
    NoHome,
    #[error("could not read settings file {path}: {detail}")]
    Read { path: PathBuf, detail: String },
    #[error("could not write {path}: {detail}")]
    Write { path: PathBuf, detail: String },
    #[error("settings file {path} is not valid JSON: {detail}")]
    Parse { path: PathBuf, detail: String },
}
