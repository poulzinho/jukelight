//! The stored Music Assistant connection: its address in the settings and
//! its token as an encrypted secret, changed only together.

use std::sync::{Arc, Mutex, PoisonError};

use jukelight_domain::{MusicAssistantAddress, SettingsChange};
use tokio::sync::watch;

use crate::{
    ChangeError, Secret, SecretName, SecretStore, SecretValue, SettingsService, StorageError,
};

const TOKEN: SecretName = SecretName::MusicAssistantToken;

/// What the admin may know about the token: never the token itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenState {
    Set,
    NotSet,
    /// Stored, but it can't be decrypted; connecting again replaces it.
    Unreadable,
}

/// The connection as the admin API shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionStatus {
    pub address: Option<MusicAssistantAddress>,
    pub token: TokenState,
}

/// Keeps the address and the token together, and announces the readable
/// token, so the provider can follow every change.
pub struct MusicAssistantConnection {
    settings: Arc<SettingsService>,
    secrets: Arc<dyn SecretStore>,
    token: watch::Sender<Option<Secret>>,
    changing: Mutex<()>,
}

impl MusicAssistantConnection {
    /// Reads the stored token once; an unreadable one counts as none.
    pub fn new(
        settings: Arc<SettingsService>,
        secrets: Arc<dyn SecretStore>,
    ) -> Result<Self, StorageError> {
        let token = match secrets.get(TOKEN)? {
            SecretValue::Set(token) => Some(token),
            SecretValue::NotSet | SecretValue::Unreadable => None,
        };
        Ok(Self {
            settings,
            secrets,
            token: watch::Sender::new(token),
            changing: Mutex::new(()),
        })
    }

    pub fn status(&self) -> Result<ConnectionStatus, StorageError> {
        Ok(ConnectionStatus {
            address: self.settings.current().music_assistant().cloned(),
            token: match self.secrets.get(TOKEN)? {
                SecretValue::Set(_) => TokenState::Set,
                SecretValue::NotSet => TokenState::NotSet,
                SecretValue::Unreadable => TokenState::Unreadable,
            },
        })
    }

    /// The readable token now and after every change; `None` without one.
    pub fn subscribe_token(&self) -> watch::Receiver<Option<Secret>> {
        self.token.subscribe()
    }

    /// Stores a connection that has been tested: the token first, so an
    /// address never names a missing token.
    pub fn store(
        &self,
        address: &MusicAssistantAddress,
        token: &Secret,
    ) -> Result<ConnectionStatus, ChangeError> {
        let _changing = self.changing.lock().unwrap_or_else(PoisonError::into_inner);
        self.secrets.put(TOKEN, token)?;
        self.settings.change(SettingsChange {
            music_assistant: Some(Some(address.as_str().to_owned())),
            ..SettingsChange::default()
        })?;
        self.token.send_replace(Some(token.clone()));
        Ok(self.status()?)
    }

    /// Removes the address, then the token.
    pub fn remove(&self) -> Result<ConnectionStatus, ChangeError> {
        let _changing = self.changing.lock().unwrap_or_else(PoisonError::into_inner);
        self.settings.change(SettingsChange {
            music_assistant: Some(None),
            ..SettingsChange::default()
        })?;
        self.secrets.remove(TOKEN)?;
        self.token.send_replace(None);
        Ok(self.status()?)
    }
}
