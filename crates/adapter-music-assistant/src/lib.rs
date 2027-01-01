//! Music Assistant session provider: recognises Music Assistant streams on
//! the player and follows its playback through Music Assistant's HTTP API.

pub mod api;
mod claim;
mod connect;
mod discovery;
mod mapping;
mod provider;

pub use claim::ClaimRule;
pub use connect::{MusicAssistantClient, TOKEN_NAME};
pub use discovery::{MdnsServerDiscovery, ServerAnnouncement, servers_from};
pub use mapping::{Responses, UP_NEXT, music_assistant_queue, to_content};
pub use provider::{MusicAssistantConfig, MusicAssistantProvider, Timing, Token};
