use std::sync::{Arc, Mutex, PoisonError};

use jukelight_domain::{Refused, Settings, SettingsChange};
use tokio::sync::watch;

use crate::{Secret, SecretName, SettingsRepository, SettingsWithSecret, StorageError};

/// Keeps the settings: loads them at start, stores each change, then
/// publishes it to everyone who follows them.
pub struct SettingsService {
    repository: Arc<dyn SettingsRepository>,
    current: watch::Sender<Settings>,
    /// One change at a time, so a save and its publication stay in order.
    changing: Mutex<()>,
}

/// The service, and whether its settings came from the seed (the first
/// start with this storage) rather than from storage.
pub struct Opened {
    pub service: SettingsService,
    pub seeded: bool,
}

/// Why a change wasn't applied.
#[derive(Debug, thiserror::Error)]
pub enum ChangeError {
    #[error(transparent)]
    Refused(#[from] Refused),
    #[error(transparent)]
    Storage(#[from] StorageError),
}

impl SettingsService {
    /// Loads the stored settings; before the first save, stores `seed()`
    /// and uses it.
    pub fn open(
        repository: Arc<dyn SettingsRepository>,
        seed: impl FnOnce() -> Settings,
    ) -> Result<Opened, StorageError> {
        let (settings, seeded) = if let Some(settings) = repository.load()? {
            (settings, false)
        } else {
            let settings = seed();
            repository.save(&settings)?;
            (settings, true)
        };
        Ok(Opened {
            service: Self {
                repository,
                current: watch::channel(settings).0,
                changing: Mutex::new(()),
            },
            seeded,
        })
    }

    pub fn current(&self) -> Settings {
        self.current.borrow().clone()
    }

    /// The settings now and after every change.
    pub fn subscribe(&self) -> watch::Receiver<Settings> {
        self.current.subscribe()
    }

    /// Applies `change`, stores the result, then publishes it. A refused
    /// change or a failed save changes nothing.
    /// Like [`Self::change`], but saves through `store` together with a
    /// secret, in one write.
    pub fn change_with_secret(
        &self,
        change: SettingsChange,
        store: &dyn SettingsWithSecret,
        name: SecretName,
        secret: Option<&Secret>,
    ) -> Result<Settings, ChangeError> {
        let _changing = self.changing.lock().unwrap_or_else(PoisonError::into_inner);
        let next = self.current.borrow().change(change)?;
        store.save_with_secret(&next, name, secret)?;
        self.current.send_replace(next.clone());
        Ok(next)
    }

    pub fn change(&self, change: SettingsChange) -> Result<Settings, ChangeError> {
        let _changing = self.changing.lock().unwrap_or_else(PoisonError::into_inner);
        let next = self.current.borrow().change(change)?;
        self.repository.save(&next)?;
        self.current.send_replace(next.clone());
        Ok(next)
    }
}
