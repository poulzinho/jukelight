//! Opening the stored settings at start: the database in `DATA_DIR`, the
//! one-time import from the environment, and what to log about it.

use std::sync::Arc;

use jukelight_adapter_sqlite::{Database, EncryptedSecrets, OpenError};
use jukelight_application::{SettingsService, StorageError};

use crate::config::{Config, SEED_VARIABLES};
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
    let seed = config.seed.settings.clone();
    let opened = SettingsService::open(Arc::clone(&database) as _, || seed)?;

    let mut messages = if opened.seeded {
        let mut messages = vec![Message::Info(
            if config.seed.set.is_empty() {
                "stored the default settings; set Jukelight up in the admin app"
            } else {
                "imported the settings from the environment; change them in the admin app from now on"
            }
            .into(),
        )];
        messages.extend(config.seed.warnings.iter().cloned().map(Message::Warn));
        messages
    } else {
        config
            .seed
            .set
            .iter()
            .map(|key| {
                let setting = SEED_VARIABLES
                    .iter()
                    .find(|(variable, _)| variable == key)
                    .map_or("it", |(_, setting)| *setting);
                Message::Warn(format!(
                    "{key} is set but ignored; change {setting} in the admin app"
                ))
            })
            .collect()
    };
    messages.extend(key_warning);
    Ok(Opened {
        service: opened.service,
        database,
        secrets,
        messages,
    })
}

impl Message {
    pub fn log(&self) {
        match self {
            Self::Info(message) => tracing::info!("{message}"),
            Self::Warn(message) => tracing::warn!("{message}"),
        }
    }
}
