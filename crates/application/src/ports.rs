use std::time::{Duration, SystemTime, UNIX_EPOCH};

use futures::future::BoxFuture;
use futures::stream::BoxStream;
use jukelight_domain::{
    ArtworkRef, Brand, Content, DeviceSnapshot, MusicAssistantAddress, PlayerAddress, PlugAddress,
    Settings, Timestamp,
};

/// Follows one device and reports what it is doing.
pub trait DeviceMonitor: Send + Sync + 'static {
    /// Device snapshots, starting now. Ends only when the monitor stops.
    fn snapshots(&self) -> BoxStream<'static, DeviceSnapshot>;
}

/// Something that can drive a device (a session) and knows its content.
pub trait SessionProvider: Send + Sync + 'static {
    /// Shown as the session label, e.g. "Music Assistant".
    fn label(&self) -> &str;

    /// The provider's own brand, e.g. Music Assistant's, if it has one.
    fn brand(&self) -> Option<Brand> {
        None
    }

    /// Whether this provider is driving the device. Decided from the
    /// provider's configuration and the device snapshot alone, without
    /// contacting the provider.
    fn claims(&self, device: &DeviceSnapshot) -> bool;

    /// The provider's current content, or `None` while it is unreachable.
    fn content(&self) -> Option<Content>;

    /// Whether the provider is still settling the device's origin: it hasn't
    /// answered yet whether it drives the device, or it claims the device
    /// but hasn't fetched its first content. The player snapshot waits for
    /// it, briefly.
    fn settling(&self, _device: &DeviceSnapshot) -> bool {
        false
    }

    /// The current device report, given before every rebuild of the player
    /// snapshot, so the provider can start or stop following the player.
    fn follow(&self, device: &DeviceSnapshot);

    /// Forgets everything about the player followed so far: Jukelight now
    /// follows another player, or none. Its next `follow` starts afresh.
    fn reset(&self) {}

    /// Ticks whenever `content()` has changed, so the snapshot can be rebuilt
    /// even when the device reports nothing new.
    fn updates(&self) -> BoxStream<'static, ()>;
}

pub trait Clock: Send + Sync + 'static {
    fn now(&self) -> Timestamp;
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Timestamp {
        let millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| {
                u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
            });
        Timestamp::from_millis(millis)
    }
}

/// Opaque id under which the backend serves a piece of artwork.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ArtworkId(String);

impl ArtworkId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub content_type: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArtworkError {
    /// The id was never issued.
    Unknown,
    /// The artwork's source failed.
    Source(String),
}

/// Which version of an image to serve.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArtworkSize {
    /// As the source has it, for example for queue thumbnails.
    Original,
    /// The largest version the source offers, for the track's cover.
    Large,
    /// A tiny version, stretched over the screen as a blurred backdrop.
    Backdrop,
}

/// Logos the user supplied for brands, such as music services, the player's
/// maker or Hi-Res. The project itself ships none.
pub trait BrandLogos: Send + Sync + 'static {
    /// The version of `brand`'s logo (it changes when the file is
    /// replaced), or `None` when the user supplied none.
    fn version(&self, brand: &Brand) -> Option<u64>;

    /// The logo itself, or `None` when the user supplied none.
    fn logo(&self, brand: &Brand) -> Option<Image>;
}

/// Issues opaque artwork ids and serves the images behind them.
pub trait ArtworkSource: Send + Sync + 'static {
    fn issue(&self, artwork: &ArtworkRef) -> ArtworkId;
    fn fetch(
        &self,
        id: &ArtworkId,
        size: ArtworkSize,
    ) -> BoxFuture<'static, Result<Image, ArtworkError>>;
}

/// Storage failed: the disk is full, the database is damaged, or the like.
/// Never holds a setting's value.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("storage failed: {0}")]
pub struct StorageError(pub String);

/// Where the settings are kept between starts.
pub trait SettingsRepository: Send + Sync + 'static {
    /// The stored settings, or `None` before the first save.
    fn load(&self) -> Result<Option<Settings>, StorageError>;

    /// Replaces the stored settings, all at once.
    fn save(&self, settings: &Settings) -> Result<(), StorageError>;

    /// Whether the stored settings were saved by a version without the
    /// stored Music Assistant connection, so `MA_URL` and `MA_TOKEN` still
    /// need their one-time import. False before the first save, and after
    /// any save by this version.
    fn stored_before_music_assistant(&self) -> Result<bool, StorageError>;
}

/// A secret Jukelight sends to another service, such as a token. It never
/// prints itself, and its memory is cleared when it is dropped.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(zeroize::Zeroizing<String>);

impl Secret {
    pub fn new(value: impl Into<String>) -> Self {
        Self(zeroize::Zeroizing::new(value.into()))
    }

    /// The value, to send it where it belongs. Never log it.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("[redacted]")
    }
}

/// The secrets Jukelight keeps. Each is stored under its key and bound to
/// it, so a value can't be read under another name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SecretName {
    MusicAssistantToken,
    PlugPassword,
}

impl SecretName {
    /// The stored key, never changed once released.
    pub fn key(self) -> &'static str {
        match self {
            Self::MusicAssistantToken => "music-assistant/token",
            Self::PlugPassword => "plug/password",
        }
    }

    /// The secret's name in log lines and messages.
    pub fn label(self) -> &'static str {
        match self {
            Self::MusicAssistantToken => "Music Assistant token",
            Self::PlugPassword => "plug password",
        }
    }
}

/// What reading a secret found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SecretValue {
    Set(Secret),
    NotSet,
    /// Stored, but it can't be decrypted: another key, or a damaged value.
    Unreadable,
}

/// Where secrets are kept, encrypted, between starts.
pub trait SecretStore: Send + Sync + 'static {
    fn get(&self, name: SecretName) -> Result<SecretValue, StorageError>;

    /// Stores `secret` under `name`, replacing any value.
    fn put(&self, name: SecretName, secret: &Secret) -> Result<(), StorageError>;

    /// Removes the secret; removing one that isn't set is fine.
    fn remove(&self, name: SecretName) -> Result<(), StorageError>;
}

/// Why Jukelight couldn't get a token by logging in to Music Assistant.
/// Never holds a value that was sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum LoginError {
    #[error("nothing answers at this address")]
    NoAnswer,
    #[error("the answer isn't from Music Assistant")]
    NotMusicAssistant,
    #[error("Music Assistant refused the username or password")]
    WrongCredentials,
    #[error("Music Assistant doesn't let this user create a token")]
    NotAllowed,
}

/// Logs in to Music Assistant once and creates a long-lived token named
/// "Jukelight". The password and the login's session token are dropped.
pub trait MusicAssistantLogin: Send + Sync + 'static {
    fn create_token(
        &self,
        address: &MusicAssistantAddress,
        username: &str,
        password: &Secret,
    ) -> BoxFuture<'static, Result<Secret, LoginError>>;
}

/// A Music Assistant server that answered, and its version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerInfo {
    pub version: String,
}

/// Why a Music Assistant connection doesn't work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum TestError {
    #[error("nothing answers at this address")]
    NoAnswer,
    #[error("the answer isn't from Music Assistant")]
    NotMusicAssistant,
    #[error("Music Assistant refused the token")]
    TokenRefused,
}

/// Checks that an address answers as Music Assistant and accepts a token.
pub trait MusicAssistantProbe: Send + Sync + 'static {
    fn test(
        &self,
        address: &MusicAssistantAddress,
        token: &Secret,
    ) -> BoxFuture<'static, Result<ServerInfo, TestError>>;
}

/// A Music Assistant server announced on the network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundServer {
    pub name: String,
    pub address: MusicAssistantAddress,
}

/// Finds Music Assistant servers that announce themselves.
pub trait MusicAssistantDiscovery: Send + Sync + 'static {
    /// The servers announced within `wait`, each once.
    fn discover(&self, wait: Duration) -> BoxFuture<'static, Vec<FoundServer>>;
}

/// Stores the settings and one secret together, all or nothing, so a
/// connection's address and token never part.
pub trait SettingsWithSecret: Send + Sync + 'static {
    /// Saves `settings` and sets the secret (`None` removes it).
    fn save_with_secret(
        &self,
        settings: &Settings,
        name: SecretName,
        secret: Option<&Secret>,
    ) -> Result<(), StorageError>;
}

/// A plug that answered a test: a Shelly of generation 2 or later.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbedPlug {
    pub generation: u32,
    pub model: String,
    /// Whether the plug asks for a password.
    pub authentication: bool,
}

/// Why a plug's address doesn't do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PlugProbeError {
    #[error("nothing answers at this address")]
    NoAnswer,
    #[error("the answer isn't from a Shelly")]
    NotAShelly,
    #[error("a Shelly of generation 1 answers, which isn't supported")]
    ShellyGen1,
}

/// Tests a plug's address without switching it and without its password.
pub trait PlugProbe: Send + Sync + 'static {
    fn test(&self, address: &PlugAddress)
    -> BoxFuture<'static, Result<ProbedPlug, PlugProbeError>>;
}

/// The display agent's token as stored: its SHA-256 hash, never the token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredAgentToken {
    pub hash: String,
    pub created_at: Timestamp,
}

/// Where the one agent token's hash is kept.
pub trait AgentTokenRepository: Send + Sync + 'static {
    fn agent_token(&self) -> Result<Option<StoredAgentToken>, StorageError>;

    /// Stores `token`, replacing any earlier one.
    fn replace_agent_token(&self, token: &StoredAgentToken) -> Result<(), StorageError>;
}

/// The one admin: the username and the password's hash, never the password.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminAccount {
    /// Random and new for each admin, so a session started by a removed
    /// admin never works for the next one.
    pub id: String,
    pub username: String,
    /// A self-describing hash string (algorithm, parameters, salt, hash).
    pub password_hash: String,
}

/// A session to store: the hash of its token, never the token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSession {
    pub token_hash: String,
    pub expires_at: Timestamp,
}

/// A stored session of the current admin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminSession {
    pub username: String,
    pub expires_at: Timestamp,
}

/// Where the admin account and its sessions are kept. Sessions are stored
/// by the hash of their token, so the stored data can't be used to log in,
/// and each belongs to the admin that started it.
pub trait AdminRepository: Send + Sync + 'static {
    fn admin(&self) -> Result<Option<AdminAccount>, StorageError>;

    /// Stores `account` and its first session, both or neither, unless an
    /// admin exists; `false` when one does.
    fn create_admin(
        &self,
        account: &AdminAccount,
        session: &NewSession,
    ) -> Result<bool, StorageError>;

    /// Removes the admin and every session.
    fn remove_admin(&self) -> Result<(), StorageError>;

    /// Stores a session for the admin with `account_id`; `false`, storing
    /// nothing, when that admin no longer exists.
    fn add_session(&self, account_id: &str, session: &NewSession) -> Result<bool, StorageError>;

    /// The session, if it belongs to the current admin; `None` for an
    /// unknown session or one of a removed admin.
    fn session(&self, token_hash: &str) -> Result<Option<AdminSession>, StorageError>;

    fn remove_session(&self, token_hash: &str) -> Result<(), StorageError>;
}

/// A player found on the network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundPlayer {
    pub name: String,
    pub host: String,
    pub port: u16,
}

/// Finds players on the local network.
pub trait PlayerDiscovery: Send + Sync + 'static {
    /// The players that announce themselves within `wait`, each once, by
    /// name.
    fn discover(&self, wait: Duration) -> BoxFuture<'static, Vec<FoundPlayer>>;
}

/// What a player says about itself when tested.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbedPlayer {
    pub name: String,
    pub model: Option<String>,
}

/// Why testing an address failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ProbeError {
    #[error("nothing answers at this address")]
    NoAnswer,
    #[error("the answer isn't from a player")]
    NotAPlayer,
}

/// Tests whether a player answers at an address.
pub trait PlayerProbe: Send + Sync + 'static {
    fn probe(
        &self,
        address: &PlayerAddress,
    ) -> BoxFuture<'static, Result<ProbedPlayer, ProbeError>>;
}
