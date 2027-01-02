//! In-memory implementations of the ports, and the shared port contract
//! suites, for tests in this and other crates.

pub mod contract;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use futures::stream::BoxStream;
use futures::{FutureExt, StreamExt, stream};
use jukelight_domain::{Brand, Content, DeviceSnapshot, Origin, Settings, Timestamp};
use tokio::sync::{mpsc, watch};

use std::collections::HashMap;

use crate::{
    AdminAccount, AdminRepository, AdminSession, AgentTokenRepository, Clock, DeviceMonitor,
    LoginError, MusicAssistantLogin, MusicAssistantProbe, NewSession, Secret, SecretName,
    SecretStore, SecretValue, ServerInfo, SessionProvider, SettingsRepository, SettingsWithSecret,
    StorageError, StoredAgentToken, TestError,
};

/// A provider whose claim and content are set by the test. Setting the
/// content publishes an update; the device reports it follows are recorded.
pub struct FakeProvider {
    label: String,
    brand: Option<Brand>,
    claims: bool,
    content: Mutex<Option<Content>>,
    followed: Mutex<Vec<DeviceSnapshot>>,
    updates: watch::Sender<()>,
    resets: AtomicU64,
}

impl FakeProvider {
    pub fn claiming(label: &str, content: Option<Content>) -> Self {
        Self {
            label: label.into(),
            brand: None,
            claims: true,
            content: Mutex::new(content),
            followed: Mutex::new(Vec::new()),
            updates: watch::channel(()).0,
            resets: AtomicU64::new(0),
        }
    }

    pub fn not_claiming(label: &str) -> Self {
        Self {
            label: label.into(),
            brand: None,
            claims: false,
            content: Mutex::new(None),
            followed: Mutex::new(Vec::new()),
            updates: watch::channel(()).0,
            resets: AtomicU64::new(0),
        }
    }

    /// The same provider, with a brand; `brand` must be a valid identifier.
    #[must_use]
    pub fn with_brand(mut self, brand: &str) -> Self {
        self.brand = Brand::new(brand);
        debug_assert!(self.brand.is_some(), "not a brand identifier: {brand:?}");
        self
    }

    pub fn set_content(&self, content: Option<Content>) {
        *lock(&self.content) = content;
        self.updates.send_replace(());
    }

    /// The device reports this provider was told about, oldest first.
    /// How often the provider was told to forget its player.
    pub fn resets(&self) -> u64 {
        self.resets.load(Ordering::Relaxed)
    }

    pub fn followed(&self) -> Vec<DeviceSnapshot> {
        lock(&self.followed).clone()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Ticks whenever `sender` publishes; the stream ends with the sender.
pub fn ticks(sender: &watch::Sender<()>) -> BoxStream<'static, ()> {
    stream::unfold(sender.subscribe(), |mut receiver| async move {
        receiver.changed().await.ok().map(|()| ((), receiver))
    })
    .boxed()
}

impl SessionProvider for FakeProvider {
    fn label(&self) -> &str {
        &self.label
    }

    fn brand(&self) -> Option<Brand> {
        self.brand.clone()
    }

    /// A claiming fake claims stream origins, like a real provider would.
    fn claims(&self, device: &DeviceSnapshot) -> bool {
        self.claims && matches!(device.origin, Origin::Stream { .. })
    }

    fn content(&self) -> Option<Content> {
        lock(&self.content).clone()
    }

    fn reset(&self) {
        self.resets.fetch_add(1, Ordering::Relaxed);
    }

    fn follow(&self, device: &DeviceSnapshot) {
        lock(&self.followed).push(device.clone());
    }

    fn updates(&self) -> BoxStream<'static, ()> {
        ticks(&self.updates)
    }
}

/// A device monitor fed by the test through a channel.
pub struct FakeDeviceMonitor {
    receiver: Mutex<Option<mpsc::UnboundedReceiver<DeviceSnapshot>>>,
}

impl FakeDeviceMonitor {
    pub fn new() -> (Self, mpsc::UnboundedSender<DeviceSnapshot>) {
        let (sender, receiver) = mpsc::unbounded_channel();
        (
            Self {
                receiver: Mutex::new(Some(receiver)),
            },
            sender,
        )
    }
}

impl DeviceMonitor for FakeDeviceMonitor {
    fn snapshots(&self) -> BoxStream<'static, DeviceSnapshot> {
        let receiver = self
            .receiver
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        match receiver {
            Some(receiver) => stream::unfold(receiver, |mut receiver| async move {
                receiver.recv().await.map(|snapshot| (snapshot, receiver))
            })
            .boxed(),
            None => stream::empty().boxed(),
        }
    }
}

/// A clock that only moves when the test moves it.
#[derive(Default)]
pub struct FixedClock(AtomicU64);

impl FixedClock {
    pub fn at(millis: u64) -> Self {
        Self(AtomicU64::new(millis))
    }

    pub fn set(&self, millis: u64) {
        self.0.store(millis, Ordering::SeqCst);
    }
}

impl Clock for FixedClock {
    fn now(&self) -> Timestamp {
        Timestamp::from_millis(self.0.load(Ordering::SeqCst))
    }
}

/// Settings kept in memory; saves can be made to fail.
#[derive(Default)]
pub struct InMemorySettings {
    stored: Mutex<Option<Settings>>,
    fail_saves: AtomicBool,
    before_music_assistant: AtomicBool,
}

impl InMemorySettings {
    /// Settings as a version without the stored Music Assistant connection
    /// left them: they load, and the next save marks them as current.
    pub fn stored_by_an_older_version(settings: Settings) -> Self {
        Self {
            stored: Mutex::new(Some(settings)),
            fail_saves: AtomicBool::new(false),
            before_music_assistant: AtomicBool::new(true),
        }
    }

    /// Makes every save fail (or succeed again), as a full disk would.
    pub fn fail_saves(&self, fail: bool) {
        self.fail_saves.store(fail, Ordering::Relaxed);
    }
}

impl SettingsRepository for InMemorySettings {
    fn load(&self) -> Result<Option<Settings>, StorageError> {
        Ok(lock(&self.stored).clone())
    }

    fn save(&self, settings: &Settings) -> Result<(), StorageError> {
        if self.fail_saves.load(Ordering::Relaxed) {
            return Err(StorageError("the disk is full".into()));
        }
        *lock(&self.stored) = Some(settings.clone());
        self.before_music_assistant.store(false, Ordering::Relaxed);
        Ok(())
    }

    fn stored_before_music_assistant(&self) -> Result<bool, StorageError> {
        Ok(self.before_music_assistant.load(Ordering::Relaxed))
    }
}

/// Secrets kept in memory, in plain text: for tests only. A secret can be
/// made unreadable, as a changed key would.
#[derive(Default)]
pub struct InMemorySecrets {
    /// `None`: stored but unreadable.
    stored: Mutex<HashMap<SecretName, Option<Secret>>>,
}

impl InMemorySecrets {
    /// Makes a stored secret unreadable until it is stored again.
    pub fn make_unreadable(&self, name: SecretName) {
        lock(&self.stored).insert(name, None);
    }
}

impl SecretStore for InMemorySecrets {
    fn get(&self, name: SecretName) -> Result<SecretValue, StorageError> {
        Ok(match lock(&self.stored).get(&name) {
            None => SecretValue::NotSet,
            Some(None) => SecretValue::Unreadable,
            Some(Some(secret)) => SecretValue::Set(secret.clone()),
        })
    }

    fn put(&self, name: SecretName, secret: &Secret) -> Result<(), StorageError> {
        lock(&self.stored).insert(name, Some(secret.clone()));
        Ok(())
    }

    fn remove(&self, name: SecretName) -> Result<(), StorageError> {
        lock(&self.stored).remove(&name);
        Ok(())
    }
}

/// Saves into an in-memory settings repository and secret store together;
/// saves can be made to fail, leaving both as they were.
pub struct InMemorySettingsWithSecret {
    settings: Arc<InMemorySettings>,
    secrets: Arc<InMemorySecrets>,
    fail_saves: AtomicBool,
}

impl InMemorySettingsWithSecret {
    pub fn new(settings: Arc<InMemorySettings>, secrets: Arc<InMemorySecrets>) -> Self {
        Self {
            settings,
            secrets,
            fail_saves: AtomicBool::new(false),
        }
    }

    pub fn fail_saves(&self, fail: bool) {
        self.fail_saves.store(fail, Ordering::Relaxed);
    }
}

impl SettingsWithSecret for InMemorySettingsWithSecret {
    fn save_with_secret(
        &self,
        settings: &Settings,
        name: SecretName,
        secret: Option<&Secret>,
    ) -> Result<(), StorageError> {
        if self.fail_saves.load(Ordering::Relaxed) {
            return Err(StorageError("the disk is full".into()));
        }
        self.settings.save(settings)?;
        match secret {
            Some(secret) => self.secrets.put(name, secret),
            None => self.secrets.remove(name),
        }
    }
}

/// Music Assistant for the connection service's tests: logging in and
/// testing answer what the test set, optionally only once it opens the gate.
pub struct FakeMusicAssistant {
    login: Mutex<Result<Secret, LoginError>>,
    test: Mutex<Result<ServerInfo, TestError>>,
    gate: Arc<tokio::sync::Semaphore>,
    gated: AtomicBool,
    logins: AtomicU64,
    tested: Mutex<Vec<Secret>>,
}

impl Default for FakeMusicAssistant {
    fn default() -> Self {
        Self {
            login: Mutex::new(Ok(Secret::new("example-created-token"))),
            test: Mutex::new(Ok(ServerInfo {
                version: "2.10.6".into(),
            })),
            gate: Arc::new(tokio::sync::Semaphore::new(0)),
            gated: AtomicBool::new(false),
            logins: AtomicU64::new(0),
            tested: Mutex::new(Vec::new()),
        }
    }
}

impl FakeMusicAssistant {
    pub fn answer_login(&self, result: Result<Secret, LoginError>) {
        *lock(&self.login) = result;
    }

    pub fn answer_test(&self, result: Result<ServerInfo, TestError>) {
        *lock(&self.test) = result;
    }

    /// From now on, each login waits until [`Self::open`] lets it through.
    pub fn hold_logins(&self) {
        self.gated.store(true, Ordering::SeqCst);
    }

    /// Lets one held login through.
    pub fn open(&self) {
        self.gate.add_permits(1);
    }

    pub fn logins(&self) -> u64 {
        self.logins.load(Ordering::SeqCst)
    }

    /// The tokens tested, oldest first.
    pub fn tested(&self) -> Vec<Secret> {
        lock(&self.tested).clone()
    }
}

impl MusicAssistantLogin for FakeMusicAssistant {
    fn create_token(
        &self,
        _address: &jukelight_domain::MusicAssistantAddress,
        _username: &str,
        _password: &Secret,
    ) -> futures::future::BoxFuture<'static, Result<Secret, LoginError>> {
        self.logins.fetch_add(1, Ordering::SeqCst);
        let result = lock(&self.login).clone();
        let gate = self
            .gated
            .load(Ordering::SeqCst)
            .then(|| Arc::clone(&self.gate));
        async move {
            // Each permit lets one login through: it is used up, not returned.
            if let Some(gate) = gate
                && let Ok(permit) = gate.acquire().await
            {
                permit.forget();
            }
            result
        }
        .boxed()
    }
}

impl MusicAssistantProbe for FakeMusicAssistant {
    fn test(
        &self,
        _address: &jukelight_domain::MusicAssistantAddress,
        token: &Secret,
    ) -> futures::future::BoxFuture<'static, Result<ServerInfo, TestError>> {
        lock(&self.tested).push(token.clone());
        let result = lock(&self.test).clone();
        async move { result }.boxed()
    }
}

/// The agent token's hash, kept in memory.
#[derive(Default)]
pub struct InMemoryAgentToken {
    stored: Mutex<Option<StoredAgentToken>>,
}

impl AgentTokenRepository for InMemoryAgentToken {
    fn agent_token(&self) -> Result<Option<StoredAgentToken>, StorageError> {
        Ok(lock(&self.stored).clone())
    }

    fn replace_agent_token(&self, token: &StoredAgentToken) -> Result<(), StorageError> {
        *lock(&self.stored) = Some(token.clone());
        Ok(())
    }
}

/// The admin account and sessions, kept in memory.
#[derive(Default)]
pub struct InMemoryAdmin {
    admin: Mutex<Option<AdminAccount>>,
    /// By token hash: the admin's id and the expiry.
    sessions: Mutex<HashMap<String, (String, Timestamp)>>,
}

impl AdminRepository for InMemoryAdmin {
    fn admin(&self) -> Result<Option<AdminAccount>, StorageError> {
        Ok(lock(&self.admin).clone())
    }

    fn create_admin(
        &self,
        account: &AdminAccount,
        session: &NewSession,
    ) -> Result<bool, StorageError> {
        let mut admin = lock(&self.admin);
        if admin.is_some() {
            return Ok(false);
        }
        *admin = Some(account.clone());
        lock(&self.sessions).insert(
            session.token_hash.clone(),
            (account.id.clone(), session.expires_at),
        );
        Ok(true)
    }

    fn remove_admin(&self) -> Result<(), StorageError> {
        let mut admin = lock(&self.admin);
        *admin = None;
        lock(&self.sessions).clear();
        Ok(())
    }

    fn add_session(&self, account_id: &str, session: &NewSession) -> Result<bool, StorageError> {
        let admin = lock(&self.admin);
        if admin.as_ref().is_none_or(|admin| admin.id != account_id) {
            return Ok(false);
        }
        lock(&self.sessions).insert(
            session.token_hash.clone(),
            (account_id.to_owned(), session.expires_at),
        );
        Ok(true)
    }

    fn session(&self, token_hash: &str) -> Result<Option<AdminSession>, StorageError> {
        let admin = lock(&self.admin);
        let sessions = lock(&self.sessions);
        Ok(match (admin.as_ref(), sessions.get(token_hash)) {
            (Some(admin), Some((id, expires_at))) if *id == admin.id => Some(AdminSession {
                username: admin.username.clone(),
                expires_at: *expires_at,
            }),
            _ => None,
        })
    }

    fn remove_session(&self, token_hash: &str) -> Result<(), StorageError> {
        lock(&self.sessions).remove(token_hash);
        Ok(())
    }
}
