//! The stored Music Assistant connection: its address in the settings and
//! its token as an encrypted secret, stored and announced together.

use std::sync::{Arc, Mutex, PoisonError};

use jukelight_domain::{MusicAssistantAddress, SettingsChange};
use tokio::sync::watch;

use crate::{
    ChangeError, Secret, SecretName, SecretStore, SecretValue, SettingsService, SettingsWithSecret,
    StorageError,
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

/// A usable connection: an address with its readable token. Announced as
/// one value, so nobody sees a new address with the old token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connection {
    pub address: MusicAssistantAddress,
    pub token: Secret,
}

/// Keeps the address and the token together, and announces the usable
/// connection, so the provider can follow every change.
pub struct MusicAssistantConnection {
    settings: Arc<SettingsService>,
    secrets: Arc<dyn SecretStore>,
    store: Arc<dyn SettingsWithSecret>,
    connection: watch::Sender<Option<Connection>>,
    changing: Mutex<()>,
}

impl MusicAssistantConnection {
    /// Reads the stored connection once; an unreadable token counts as none.
    pub fn new(
        settings: Arc<SettingsService>,
        secrets: Arc<dyn SecretStore>,
        store: Arc<dyn SettingsWithSecret>,
    ) -> Result<Self, StorageError> {
        let address = settings.current().music_assistant().cloned();
        let connection = match (address, secrets.get(TOKEN)?) {
            (Some(address), SecretValue::Set(token)) => Some(Connection { address, token }),
            _ => None,
        };
        Ok(Self {
            settings,
            secrets,
            store,
            connection: watch::Sender::new(connection),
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

    /// The usable connection now and after every change; `None` without.
    pub fn subscribe(&self) -> watch::Receiver<Option<Connection>> {
        self.connection.subscribe()
    }

    /// Stores a tested connection: the address and the token in one write,
    /// announced only once it succeeded.
    pub fn store(
        &self,
        address: &MusicAssistantAddress,
        token: &Secret,
    ) -> Result<ConnectionStatus, ChangeError> {
        self.write(Some(Connection {
            address: address.clone(),
            token: token.clone(),
        }))
    }

    /// Removes the address and the token in one write.
    pub fn remove(&self) -> Result<ConnectionStatus, ChangeError> {
        self.write(None)
    }

    fn write(&self, next: Option<Connection>) -> Result<ConnectionStatus, ChangeError> {
        let _changing = self.changing.lock().unwrap_or_else(PoisonError::into_inner);
        let change = SettingsChange {
            music_assistant: Some(next.as_ref().map(|c| c.address.as_str().to_owned())),
            ..SettingsChange::default()
        };
        let token = next.as_ref().map(|c| &c.token);
        self.settings
            .change_with_secret(change, self.store.as_ref(), TOKEN, token)?;
        self.connection.send_replace(next);
        Ok(self.status()?)
    }
}
