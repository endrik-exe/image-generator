//! Credential storage adapter for the OpenRouter API key.
//!
//! The key is stored with [`keyring`]'s `v1` interface, which selects Windows
//! Credential Manager on Windows, Keychain on macOS, and the Secret Service on
//! Linux (via zbus). There is no plaintext fallback: a store that cannot hold a
//! secret is surfaced as an error instead of being worked around.

use crate::config::{CREDENTIAL_SERVICE, CREDENTIAL_USER};

/// A credential store handle behind a tiny trait so tests can substitute an
/// in-memory fake without touching the OS keychain.
pub trait CredentialStore: Send + Sync {
    fn get_key(&self) -> Result<Option<String>, CredentialError>;
    fn set_key(&self, key: &str) -> Result<(), CredentialError>;
    fn delete_key(&self) -> Result<(), CredentialError>;
}

/// Default credential store implementation keyed by the system keyring.
#[derive(Debug, Default, Clone)]
pub struct KeyringStore;

impl KeyringStore {
    fn entry(&self) -> Result<keyring::v1::Entry, CredentialError> {
        keyring::v1::Entry::new(CREDENTIAL_SERVICE, CREDENTIAL_USER).map_err(CredentialError::Store)
    }
}

impl CredentialStore for KeyringStore {
    fn get_key(&self) -> Result<Option<String>, CredentialError> {
        let entry = self.entry()?;
        match entry.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(keyring::v1::Error::NoEntry) => Ok(None),
            Err(e) => Err(CredentialError::Store(e)),
        }
    }

    fn set_key(&self, key: &str) -> Result<(), CredentialError> {
        self.entry()?
            .set_password(key)
            .map_err(CredentialError::Store)
    }

    fn delete_key(&self) -> Result<(), CredentialError> {
        let entry = self.entry()?;
        match entry.delete_credential() {
            Ok(()) => Ok(()),
            Err(keyring::v1::Error::NoEntry) => Ok(()),
            Err(e) => Err(CredentialError::Store(e)),
        }
    }
}

/// Errors raised when reading or writing the credential store.
#[derive(Debug, thiserror::Error)]
pub enum CredentialError {
    #[error("secure credential storage is unavailable: {0}")]
    Store(#[source] keyring::v1::Error),

    #[cfg(test)]
    #[error("fake store failure: {0}")]
    Fake(String),
}

#[cfg(test)]
pub(crate) mod fakes {
    use super::*;

    /// In-memory store for focused offline tests.
    #[derive(Debug, Default, Clone)]
    pub struct MemoryStore {
        pub value: std::sync::Arc<std::sync::Mutex<Option<String>>>,
        pub fail: std::sync::Arc<std::sync::Mutex<Option<String>>>,
    }

    impl MemoryStore {
        pub fn new() -> Self {
            Self::default()
        }

        pub fn with_value(value: &str) -> Self {
            Self {
                value: std::sync::Arc::new(std::sync::Mutex::new(Some(value.to_owned()))),
                fail: std::sync::Arc::new(std::sync::Mutex::new(None)),
            }
        }

        pub fn set_fail(&self, msg: &str) {
            *self.fail.lock().unwrap() = Some(msg.to_owned());
        }
    }

    impl CredentialStore for MemoryStore {
        fn get_key(&self) -> Result<Option<String>, CredentialError> {
            if let Some(msg) = self.fail.lock().unwrap().clone() {
                return Err(CredentialError::Fake(msg));
            }
            Ok(self.value.lock().unwrap().clone())
        }

        fn set_key(&self, key: &str) -> Result<(), CredentialError> {
            if let Some(msg) = self.fail.lock().unwrap().clone() {
                return Err(CredentialError::Fake(msg));
            }
            *self.value.lock().unwrap() = Some(key.to_owned());
            Ok(())
        }

        fn delete_key(&self) -> Result<(), CredentialError> {
            if let Some(msg) = self.fail.lock().unwrap().clone() {
                return Err(CredentialError::Fake(msg));
            }
            *self.value.lock().unwrap() = None;
            Ok(())
        }
    }
}
