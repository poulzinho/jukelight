//! Opening the stored settings at start: the database in `DATA_DIR`, the
//! one-time import from the environment, and what to log about it.

use std::sync::Arc;

use jukelight_adapter_sqlite::{Database, EncryptedSecrets, OpenError};
use jukelight_application::{
    ChangeError, SecretName, SecretStore, SecretValue, SettingsRepository, SettingsService,
    StorageError,
};
use jukelight_domain::{MusicAssistantAddress, SettingsChange};

use crate::config::{Config, MUSIC_ASSISTANT_VARIABLES, SEED_VARIABLES};
use crate::secret_key::{self, KeyError};

/// The settings service, the database behind it, and what to log about
/// opening it.
pub struct Opened {
    pub service: SettingsService,
    pub database: Arc<Database>,
    /// The secrets in the same database, encrypted with the loaded key.
    pub secrets: Arc<EncryptedSecrets>,
    pub messages: Vec<Message>,
}

/// A line for the log, once logging is set up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    Info(String),
    Warn(String),
}

#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    #[error("DATA_DIR: {0}")]
    DataDir(#[from] OpenError),
    #[error(transparent)]
    SecretKey(#[from] KeyError),
    #[error("cannot read the settings: {0}")]
    Storage(#[from] StorageError),
}

/// Opens the settings in `config.data_dir`. On the first start, stores the
/// seed from the environment; on later starts, names each seed variable
/// still set as ignored.
pub fn open(config: &Config) -> Result<Opened, SettingsError> {
    let database = Arc::new(Database::open(&config.data_dir)?);
    let (key, key_warning) = secret_key::load(&config.data_dir, config.secret_key.as_ref())?;
    let secrets = Arc::new(EncryptedSecrets::new(Arc::clone(&database), &key));
    drop(key);

    // MA_URL and MA_TOKEN are imported on the first start, and once more
    // into settings stored by a version without them. The token goes first:
    // an address without a token counts as not connected, and a crash in
    // between imports again on the next start.
    let fresh = database.load()?.is_none();
    let upgrading = !fresh && database.stored_before_music_assistant()?;
    let import = (fresh || upgrading)
        .then(|| config.seed.music_assistant.clone())
        .flatten();
    if let Some((_, token)) = &import {
        secrets.put(SecretName::MusicAssistantToken, token)?;
    }
    let address_change = |address: Option<&MusicAssistantAddress>| SettingsChange {
        music_assistant: Some(address.map(|address| address.as_str().to_owned())),
        ..SettingsChange::default()
    };
    let seed = match &import {
        Some((address, _)) if fresh => config
            .seed
            .settings
            .change(address_change(Some(address)))
            .map_err(|refused| StorageError(refused.to_string()))?,
        _ => config.seed.settings.clone(),
    };
    let opened = SettingsService::open(Arc::clone(&database) as _, || seed)?;
    if upgrading {
        // Saved even without an import: the settings are current from now on.
        let change = import
            .as_ref()
            .map_or_else(SettingsChange::default, |(address, _)| {
                address_change(Some(address))
            });
        opened.service.change(change).map_err(|error| match error {
            ChangeError::Storage(error) => error,
            ChangeError::Refused(refused) => StorageError(refused.to_string()),
        })?;
    }

    let mut messages = start_messages(config, opened.seeded, upgrading, import.is_some());
    messages.extend(key_warning);
    if secrets.get(SecretName::MusicAssistantToken)? == SecretValue::Unreadable {
        messages.push(Message::Warn(format!(
            "the {} can't be read (the secret key changed, or the value is damaged); connect Music Assistant again in the admin app",
            SecretName::MusicAssistantToken.label()
        )));
    }
    Ok(Opened {
        service: opened.service,
        database,
        secrets,
        messages,
    })
}

/// What to log about the settings at start: the first start's import, or
/// the variables still set but ignored.
fn start_messages(config: &Config, seeded: bool, upgrading: bool, imported: bool) -> Vec<Message> {
    if seeded {
        let mut messages = vec![Message::Info(
            if config.seed.set.is_empty() {
                "stored the default settings; set Jukelight up in the admin app"
            } else {
                "imported the settings from the environment; change them in the admin app from now on"
            }
            .into(),
        )];
        messages.extend(config.seed.warnings.iter().cloned().map(Message::Warn));
        messages.extend(
            config
                .seed
                .music_assistant_warning
                .clone()
                .map(Message::Warn),
        );
        messages
    } else {
        let mut messages = Vec::new();
        if upgrading {
            if imported {
                messages.push(Message::Info(
                    "imported MA_URL and MA_TOKEN from the environment; change Music Assistant in the admin app from now on".into(),
                ));
            }
            messages.extend(
                config
                    .seed
                    .music_assistant_warning
                    .clone()
                    .map(Message::Warn),
            );
        }
        messages.extend(
            config
                .seed
                .set
                .iter()
                .filter(|key| !(upgrading && MUSIC_ASSISTANT_VARIABLES.contains(key)))
                .map(|key| {
                    let setting = SEED_VARIABLES
                        .iter()
                        .find(|(variable, _)| variable == key)
                        .map_or("it", |(_, setting)| *setting);
                    Message::Warn(format!(
                        "{key} is set but ignored; change {setting} in the admin app"
                    ))
                }),
        );
        messages
    }
}

impl Message {
    pub fn log(&self) {
        match self {
            Self::Info(message) => tracing::info!("{message}"),
            Self::Warn(message) => tracing::warn!("{message}"),
        }
    }
}
