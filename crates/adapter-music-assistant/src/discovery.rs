//! Finding Music Assistant servers by their mDNS announcement (spec:
//! session-music-assistant, "Finding Music Assistant servers").

use std::collections::BTreeMap;
use std::net::Ipv4Addr;
use std::time::Duration;

use futures::FutureExt;
use futures::future::BoxFuture;
use jukelight_application::{FoundServer, MusicAssistantDiscovery};
use jukelight_domain::MusicAssistantAddress;

/// The service Music Assistant announces.
const SERVICE: &str = "_mass._tcp.local.";

/// One mDNS announcement, as the network delivered it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerAnnouncement {
    /// The instance and its service, for example
    /// `0123456789abcdef._mass._tcp.local.`.
    pub fullname: String,
    pub addresses: Vec<Ipv4Addr>,
    pub port: u16,
    /// The TXT record; Music Assistant puts its `name` here.
    pub txt: BTreeMap<String, String>,
}

/// The servers among `announcements`: only Music Assistant's service, each
/// instance once, at its lowest IPv4 address, sorted by name. An instance
/// without an IPv4 address is left out.
pub fn servers_from(
    announcements: impl IntoIterator<Item = ServerAnnouncement>,
) -> Vec<FoundServer> {
    let mut servers: BTreeMap<String, (String, Ipv4Addr, u16)> = BTreeMap::new();
    for announcement in announcements {
        let Some(instance) = announcement
            .fullname
            .strip_suffix(SERVICE)
            .and_then(|name| name.strip_suffix('.'))
        else {
            continue;
        };
        let Some(address) = announcement.addresses.iter().min().copied() else {
            continue;
        };
        let name = announcement
            .txt
            .get("name")
            .map(|name| name.trim())
            .filter(|name| !name.is_empty())
            .unwrap_or(instance)
            .to_owned();
        let found = (name, address, announcement.port);
        servers
            .entry(instance.to_owned())
            .and_modify(|known| {
                if (found.1, found.2) < (known.1, known.2) {
                    *known = found.clone();
                }
            })
            .or_insert(found);
    }
    let mut found: Vec<FoundServer> = servers
        .into_values()
        .filter_map(|(name, address, port)| {
            let address = MusicAssistantAddress::new(&format!("http://{address}:{port}")).ok()?;
            Some(FoundServer { name, address })
        })
        .collect();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

/// Browses the local network over mDNS. Needs host networking in Docker:
/// multicast doesn't cross Docker's bridge.
#[derive(Debug, Default, Clone, Copy)]
pub struct MdnsServerDiscovery;

impl MusicAssistantDiscovery for MdnsServerDiscovery {
    fn discover(&self, wait: Duration) -> BoxFuture<'static, Vec<FoundServer>> {
        async move {
            tokio::task::spawn_blocking(move || servers_from(browse(wait)))
                .await
                .unwrap_or_default()
        }
        .boxed()
    }
}

/// The announcements received within `wait`; none when mDNS can't start.
/// The same loop as the BluOS adapter's: adapters don't depend on each
/// other, and a crate for these few lines isn't worth it.
fn browse(wait: Duration) -> Vec<ServerAnnouncement> {
    let daemon = match mdns_sd::ServiceDaemon::new() {
        Ok(daemon) => daemon,
        Err(error) => {
            tracing::warn!(%error, "cannot search the network for Music Assistant");
            return Vec::new();
        }
    };
    let receiver = match daemon.browse(SERVICE) {
        Ok(receiver) => receiver,
        Err(error) => {
            tracing::warn!(%error, "cannot search the network for Music Assistant");
            let _ = daemon.shutdown();
            return Vec::new();
        }
    };
    let deadline = std::time::Instant::now() + wait;
    let mut announcements = Vec::new();
    while let Some(left) = deadline.checked_duration_since(std::time::Instant::now()) {
        match receiver.recv_timeout(left) {
            Ok(mdns_sd::ServiceEvent::ServiceResolved(service)) => {
                announcements.push(ServerAnnouncement {
                    fullname: service.get_fullname().to_owned(),
                    addresses: service.get_addresses_v4().into_iter().collect(),
                    port: service.get_port(),
                    txt: service
                        .get_properties()
                        .iter()
                        .map(|property| (property.key().to_owned(), property.val_str().to_owned()))
                        .collect(),
                });
            }
            Ok(_) => {}
            Err(_) => break,
        }
    }
    let _ = daemon.shutdown();
    announcements
}
