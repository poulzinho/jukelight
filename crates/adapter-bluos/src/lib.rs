//! Device monitor for BluOS players (BluOS Custom Integration API).

mod discovery;
mod mapping;
mod monitor;
pub mod parse;

pub use discovery::{Announcement, BluosProbe, MdnsDiscovery, players_from};
pub use mapping::{is_native, to_device_snapshot};
pub use monitor::{BluosConfig, BluosMonitor, Timing, base_url};
