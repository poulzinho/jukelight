//! The admin app's addresses for the kiosk, and `jukelight reset-admin`.

use std::collections::BTreeSet;
use std::net::{IpAddr, Ipv4Addr};
use std::path::Path;

use jukelight_adapter_sqlite::Database;
use jukelight_application::AdminRepository;

use crate::settings::SettingsError;

/// The admin app's addresses: `<host name>.local` first (the host's Avahi
/// announces it), then each private IPv4 address, lowest first.
pub fn admin_addresses(hostname: Option<&str>, ips: &[IpAddr], port: u16) -> Vec<String> {
    let name = hostname
        .map(str::trim)
        .and_then(|name| name.split('.').next())
        .filter(|name| !name.is_empty() && *name != "localhost");
    let private: BTreeSet<Ipv4Addr> = ips
        .iter()
        .filter_map(|ip| match ip {
            IpAddr::V4(ip) if ip.is_private() => Some(*ip),
            _ => None,
        })
        .collect();
    name.map(|name| format!("http://{name}.local:{port}/admin"))
        .into_iter()
        .chain(private.iter().map(|ip| format!("http://{ip}:{port}/admin")))
        .collect()
}

/// This machine's addresses, without Docker's own bridges. With host
/// networking, the container sees the host's name and interfaces.
pub fn local_admin_addresses(port: u16) -> Vec<String> {
    let hostname = ["/proc/sys/kernel/hostname", "/etc/hostname"]
        .iter()
        .find_map(|path| std::fs::read_to_string(path).ok())
        .or_else(|| std::env::var("HOSTNAME").ok());
    let ips: Vec<IpAddr> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter(|interface| {
            !["docker", "br-", "veth"]
                .iter()
                .any(|prefix| interface.name.starts_with(prefix))
        })
        .map(|interface| interface.ip())
        .collect();
    admin_addresses(hostname.as_deref(), &ips, port)
}

/// Removes the admin account and ends its sessions; the settings stay.
/// Returns what to tell the person who ran it.
pub fn reset_admin(data_dir: &Path) -> Result<String, SettingsError> {
    let database = Database::open(data_dir)?;
    if database.admin()?.is_none() {
        return Ok("There is no admin account. Open the admin app to create one.".into());
    }
    database.remove_admin()?;
    Ok(
        "Removed the admin account and ended its sessions; the settings stay. \
        Open the admin app to create a new admin: the kiosk shows the setup code."
            .into(),
    )
}
