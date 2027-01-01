//! The stored Music Assistant connection: its address in the settings and
//! its token as an encrypted secret, stored and announced together.

use std::sync::{Arc, Mutex, PoisonError};

use jukelight_domain::{MusicAssistantAddress, SettingsChange};
use tokio::sync::watch;

use crate::{
    ChangeError, LoginError, MusicAssistantLogin, MusicAssistantProbe, Secret, SecretName,
    SecretStore, SecretValue, SettingsService, SettingsWithSecret, StorageError, TestError,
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

/// How the admin connects: by logging in once, or with a pasted token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Credentials {
    Login { username: String, password: Secret },
    Token(Secret),
}

/// Why connecting stored nothing.
#[derive(Debug, thiserror::Error)]
pub enum ConnectError {
    #[error(transparent)]
    Login(#[from] LoginError),
    #[error(transparent)]
    Test(#[from] TestError),
    #[error(transparent)]
    Storage(#[from] ChangeError),
    /// The connection changed while Music Assistant was being asked; the
    /// later change stands.
    #[error("the Music Assistant connection changed meanwhile")]
    Overtaken,
}

/// Keeps the address and the token together, and announces the usable
/// connection, so the provider can follow every change.
pub struct MusicAssistantConnection {
    settings: Arc<SettingsService>,
    secrets: Arc<dyn SecretStore>,
    store: Arc<dyn SettingsWithSecret>,
    connection: watch::Sender<Option<Connection>>,
    /// Counts stored changes, so a connect knows whether one overtook it.
    changing: Mutex<u64>,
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
            changing: Mutex::new(0),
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

    /// Gets a token (by logging in, or the pasted one), tests it, and stores
    /// it with the address. Stores nothing when any step fails, or when the
    /// connection changed while Music Assistant was being asked.
    pub async fn connect(
        &self,
        login: &dyn MusicAssistantLogin,
        probe: &dyn MusicAssistantProbe,
        address: &MusicAssistantAddress,
        credentials: Credentials,
    ) -> Result<ConnectionStatus, ConnectError> {
        let started = *self.changing.lock().unwrap_or_else(PoisonError::into_inner);
        let token = match credentials {
            Credentials::Login { username, password } => {
                login.create_token(address, &username, &password).await?
            }
            Credentials::Token(token) => token,
        };
        probe.test(address, &token).await?;
        let next = Some(Connection {
            address: address.clone(),
            token,
        });
        self.write_if(next, Some(started))?
            .ok_or(ConnectError::Overtaken)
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
        self.write_if(next, None)?
            .ok_or_else(|| unreachable!("an unconditional write always happens"))
    }

    /// Writes `next` unless a change was stored since `unchanged_since`;
    /// `None` when one was.
    fn write_if(
        &self,
        next: Option<Connection>,
        unchanged_since: Option<u64>,
    ) -> Result<Option<ConnectionStatus>, ChangeError> {
        let mut changes = self.changing.lock().unwrap_or_else(PoisonError::into_inner);
        if unchanged_since.is_some_and(|since| since != *changes) {
            return Ok(None);
        }
        let change = SettingsChange {
            music_assistant: Some(next.as_ref().map(|c| c.address.as_str().to_owned())),
            ..SettingsChange::default()
        };
        let token = next.as_ref().map(|c| &c.token);
        self.settings
            .change_with_secret(change, self.store.as_ref(), TOKEN, token)?;
        *changes += 1;
        self.connection.send_replace(next);
        Ok(Some(self.status()?))
    }
}
