//! Finding BluOS players by their mDNS announcement, and testing whether a
//! player answers at an address.

use std::collections::BTreeMap;
use std::net::Ipv4Addr;
use std::time::Duration;

use futures::FutureExt;
use futures::future::BoxFuture;
use jukelight_application::{FoundPlayer, PlayerDiscovery, PlayerProbe, ProbeError, ProbedPlayer};
use jukelight_domain::PlayerAddress;

use crate::base_url;
use crate::parse::parse_sync_status;

/// The service BluOS players announce.
const SERVICE: &str = "_musc._tcp.local.";
const PROBE_TIMEOUT: Duration = Duration::from_secs(5);

/// One mDNS announcement, as the network delivered it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Announcement {
    /// The instance and its service, for example
    /// `Example Player._musc._tcp.local.`.
    pub fullname: String,
    pub addresses: Vec<Ipv4Addr>,
    pub port: u16,
}

/// The players among `announcements`: only BluOS's service, each instance
/// once, with its lowest IPv4 address, sorted by name. An instance without
/// an IPv4 address is left out.
pub fn players_from(announcements: impl IntoIterator<Item = Announcement>) -> Vec<FoundPlayer> {
    let mut players: BTreeMap<String, (Ipv4Addr, u16)> = BTreeMap::new();
    for announcement in announcements {
        let Some(name) = announcement
            .fullname
            .strip_suffix(SERVICE)
            .and_then(|name| name.strip_suffix('.'))
        else {
            continue;
        };
        let Some(address) = announcement.addresses.iter().min().copied() else {
            continue;
        };
        players
            .entry(name.to_owned())
            .and_modify(|(known, _)| *known = (*known).min(address))
            .or_insert((address, announcement.port));
    }
    players
        .into_iter()
        .map(|(name, (address, port))| FoundPlayer {
            name,
            host: address.to_string(),
            port,
        })
        .collect()
}

/// Browses the local network over mDNS. Needs host networking in Docker:
/// multicast doesn't cross Docker's bridge.
#[derive(Debug, Default, Clone, Copy)]
pub struct MdnsDiscovery;

impl PlayerDiscovery for MdnsDiscovery {
    fn discover(&self, wait: Duration) -> BoxFuture<'static, Vec<FoundPlayer>> {
        async move {
            tokio::task::spawn_blocking(move || players_from(browse(wait)))
                .await
                .unwrap_or_default()
        }
        .boxed()
    }
}

/// The announcements received within `wait`; none when mDNS can't start.
fn browse(wait: Duration) -> Vec<Announcement> {
    let daemon = match mdns_sd::ServiceDaemon::new() {
        Ok(daemon) => daemon,
        Err(error) => {
            tracing::warn!(%error, "cannot search the network for players");
            return Vec::new();
        }
    };
    let receiver = match daemon.browse(SERVICE) {
        Ok(receiver) => receiver,
        Err(error) => {
            tracing::warn!(%error, "cannot search the network for players");
            let _ = daemon.shutdown();
            return Vec::new();
        }
    };
    let deadline = std::time::Instant::now() + wait;
    let mut announcements = Vec::new();
    while let Some(left) = deadline.checked_duration_since(std::time::Instant::now()) {
        match receiver.recv_timeout(left) {
            Ok(mdns_sd::ServiceEvent::ServiceResolved(service)) => {
                announcements.push(Announcement {
                    fullname: service.get_fullname().to_owned(),
                    addresses: service.get_addresses_v4().into_iter().collect(),
                    port: service.get_port(),
                });
            }
            Ok(_) => {}
            Err(_) => break,
        }
    }
    let _ = daemon.shutdown();
    announcements
}

/// Asks `/SyncStatus` at an address, and only there: redirects aren't
/// followed.
#[derive(Debug, Clone)]
pub struct BluosProbe {
    client: reqwest::Client,
}

impl BluosProbe {
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap_or_default();
        Self { client }
    }
}

impl Default for BluosProbe {
    fn default() -> Self {
        Self::new()
    }
}

impl PlayerProbe for BluosProbe {
    fn probe(
        &self,
        address: &PlayerAddress,
    ) -> BoxFuture<'static, Result<ProbedPlayer, ProbeError>> {
        let client = self.client.clone();
        let url = sync_status_url(address);
        async move {
            let url = url.ok_or(ProbeError::NotAPlayer)?;
            let response = client
                .get(url.clone())
                .timeout(PROBE_TIMEOUT)
                .send()
                .await
                .map_err(|_| ProbeError::NoAnswer)?;
            if !response.status().is_success() || *response.url() != url {
                return Err(ProbeError::NotAPlayer);
            }
            let body = response.text().await.map_err(|_| ProbeError::NotAPlayer)?;
            let identity = parse_sync_status(&body).map_err(|_| ProbeError::NotAPlayer)?;
            Ok(ProbedPlayer {
                name: identity.name,
                model: identity.model,
            })
        }
        .boxed()
    }
}

/// `/SyncStatus` at the address, or `None` when the URL would point
/// anywhere else (another host, port or path).
fn sync_status_url(address: &PlayerAddress) -> Option<reqwest::Url> {
    let url = reqwest::Url::parse(&format!(
        "{}/SyncStatus",
        base_url(address.host(), address.port())
    ))
    .ok()?;
    let host = url.host_str()?;
    let host = host
        .strip_prefix('[')
        .and_then(|host| host.strip_suffix(']'))
        .unwrap_or(host);
    // An IP address may be written in several ways; compare the addresses.
    let same_host = match (
        host.parse::<std::net::IpAddr>(),
        address.host().parse::<std::net::IpAddr>(),
    ) {
        (Ok(a), Ok(b)) => a == b,
        _ => host.eq_ignore_ascii_case(address.host()),
    };
    let same = same_host
        && url.port_or_known_default() == Some(address.port())
        && url.path() == "/SyncStatus"
        && url.query().is_none()
        && url.username().is_empty();
    same.then_some(url)
}
