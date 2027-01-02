//! Jukelight's application layer: the ports adapters implement, and the
//! services that turn device reports into the snapshot the kiosk shows.

mod admin;
mod agent_token;
mod arbiter;
mod display;
mod monitor;
mod music_assistant;
mod names;
mod plug;
mod ports;
mod settings;
pub mod testing;

pub use admin::{
    AdminError, AdminService, NewAdmin, SETUP_CODE_ALPHABET, Session, SetupState, SetupView,
};
pub use agent_token::AgentTokens;
pub use arbiter::arbitrate;
pub use display::{DisplayController, DisplayHandle};
pub use monitor::{DeviceSlot, PlayerHandle, PlayerMonitor, ProviderSlot};
pub use music_assistant::{
    ConnectError, Connection, ConnectionStatus, Credentials, MusicAssistantConnection, TokenState,
};
pub use names::SpeakerNames;
pub use plug::{AgentPlug, PlugSettings, PlugStatus};
pub use ports::{
    AdminAccount, AdminRepository, AdminSession, AgentTokenRepository, ArtworkError, ArtworkId,
    ArtworkSize, ArtworkSource, BrandLogos, Clock, DeviceMonitor, FoundPlayer, FoundServer, Image,
    LoginError, MusicAssistantDiscovery, MusicAssistantLogin, MusicAssistantProbe, NewSession,
    PlayerDiscovery, PlayerProbe, PlugProbe, PlugProbeError, ProbeError, ProbedPlayer, ProbedPlug,
    Secret, SecretName, SecretStore, SecretValue, ServerInfo, SessionProvider, SettingsRepository,
    SettingsWithSecret, StorageError, StoredAgentToken, SystemClock, TestError,
};
pub use settings::{ChangeError, Opened, SettingsService};
