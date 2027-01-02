//! The smart plug's settings: its kind and address in the settings, its
//! password as an encrypted secret. Jukelight never switches the plug; the
//! display agent gets these settings and does.

use std::sync::{Arc, Mutex, PoisonError};

use jukelight_domain::{Plug, PlugKind, SettingsChange};

use crate::{
    ChangeError, Secret, SecretName, SecretStore, SecretValue, SettingsService, SettingsWithSecret,
    StorageError, TokenState,
};

const PASSWORD: SecretName = SecretName::PlugPassword;

/// The plug settings as the admin API shows them: never the password.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlugStatus {
    pub plug: Option<Plug>,
    pub password: TokenState,
}

/// What the display agent gets: the plug and its password, when readable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentPlug {
    pub plug: Plug,
    pub password: Option<Secret>,
}

/// Keeps the plug's address and password together.
pub struct PlugSettings {
    settings: Arc<SettingsService>,
    secrets: Arc<dyn SecretStore>,
    store: Arc<dyn SettingsWithSecret>,
    changing: Mutex<()>,
}

impl PlugSettings {
    pub fn new(
        settings: Arc<SettingsService>,
        secrets: Arc<dyn SecretStore>,
        store: Arc<dyn SettingsWithSecret>,
    ) -> Self {
        Self {
            settings,
            secrets,
            store,
            changing: Mutex::new(()),
        }
    }

    /// The plug and the password's state, read under the lock writes take,
    /// so they belong together.
    pub fn status(&self) -> Result<PlugStatus, StorageError> {
        let _changing = self.changing.lock().unwrap_or_else(PoisonError::into_inner);
        self.status_unlocked()
    }

    /// For callers that hold the lock already.
    fn status_unlocked(&self) -> Result<PlugStatus, StorageError> {
        Ok(PlugStatus {
            plug: self.settings.current().plug().cloned(),
            password: match self.secrets.get(PASSWORD)? {
                SecretValue::Set(_) => TokenState::Set,
                SecretValue::NotSet => TokenState::NotSet,
                SecretValue::Unreadable => TokenState::Unreadable,
            },
        })
    }

    /// Stores the plug; with a password, both in one write, else the stored
    /// password stays.
    pub fn store(
        &self,
        kind: PlugKind,
        host: &str,
        password: Option<Secret>,
    ) -> Result<PlugStatus, ChangeError> {
        let _changing = self.changing.lock().unwrap_or_else(PoisonError::into_inner);
        let change = SettingsChange {
            plug: Some(Some((kind, host.to_owned()))),
            ..SettingsChange::default()
        };
        match password {
            Some(password) => {
                self.settings.change_with_secret(
                    change,
                    self.store.as_ref(),
                    PASSWORD,
                    Some(&password),
                )?;
            }
            None => {
                self.settings.change(change)?;
            }
        }
        Ok(self.status_unlocked()?)
    }

    /// Removes the plug and its password, in one write.
    pub fn remove(&self) -> Result<PlugStatus, ChangeError> {
        let _changing = self.changing.lock().unwrap_or_else(PoisonError::into_inner);
        let change = SettingsChange {
            plug: Some(None),
            ..SettingsChange::default()
        };
        self.settings
            .change_with_secret(change, self.store.as_ref(), PASSWORD, None)?;
        Ok(self.status_unlocked()?)
    }

    /// The plug and its password, for the display agent only. Both are
    /// read under the lock writes take, so they belong together.
    pub fn for_agent(&self) -> Result<Option<AgentPlug>, StorageError> {
        let _changing = self.changing.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(plug) = self.settings.current().plug().cloned() else {
            return Ok(None);
        };
        let password = match self.secrets.get(PASSWORD)? {
            SecretValue::Set(password) => Some(password),
            SecretValue::NotSet | SecretValue::Unreadable => None,
        };
        Ok(Some(AgentPlug { plug, password }))
    }
}
