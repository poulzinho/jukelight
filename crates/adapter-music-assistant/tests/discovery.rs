//! Spec: session-music-assistant, "Finding Music Assistant servers", from
//! parsed announcements (the fields Music Assistant 2.10.6 announces).

#![allow(clippy::unwrap_used, clippy::expect_used)] // tests may panic on bad test data

use std::collections::BTreeMap;
use std::net::Ipv4Addr;

use jukelight_adapter_music_assistant::{ServerAnnouncement, servers_from};
use jukelight_application::FoundServer;
use jukelight_domain::MusicAssistantAddress;

fn announcement(
    fullname: &str,
    addresses: &[Ipv4Addr],
    port: u16,
    name: Option<&str>,
) -> ServerAnnouncement {
    let mut txt = BTreeMap::from([
        (
            "server_id".to_owned(),
            "0123456789abcdef0123456789abcdef".to_owned(),
        ),
        ("server_version".to_owned(), "2.10.6".to_owned()),
    ]);
    if let Some(name) = name {
        txt.insert("name".into(), name.into());
    }
    ServerAnnouncement {
        fullname: fullname.into(),
        addresses: addresses.to_vec(),
        port,
        txt,
    }
}

#[test]
fn one_server_found() {
    let found = servers_from(vec![announcement(
        "0123456789abcdef0123456789abcdef._mass._tcp.local.",
        &[Ipv4Addr::new(192, 168, 1, 50)],
        8095,
        Some("Music Assistant"),
    )]);
    assert_eq!(
        found,
        [FoundServer {
            name: "Music Assistant".into(),
            address: MusicAssistantAddress::new("http://192.168.1.50:8095").unwrap(),
        }]
    );
}

#[test]
fn other_services_are_ignored() {
    let found = servers_from(vec![announcement(
        "Example Player._musc._tcp.local.",
        &[Ipv4Addr::new(192, 168, 1, 40)],
        11000,
        None,
    )]);
    assert_eq!(found, []);
}

#[test]
fn each_server_once_with_its_lowest_address() {
    let fullname = "0123456789abcdef0123456789abcdef._mass._tcp.local.";
    let found = servers_from(vec![
        announcement(
            fullname,
            &[Ipv4Addr::new(192, 168, 1, 51)],
            8095,
            Some("Music Assistant"),
        ),
        announcement(
            fullname,
            &[
                Ipv4Addr::new(192, 168, 1, 50),
                Ipv4Addr::new(192, 168, 1, 52),
            ],
            8095,
            Some("Music Assistant"),
        ),
    ]);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].address.as_str(), "http://192.168.1.50:8095");
}

#[test]
fn without_a_name_the_instance_names_it() {
    let found = servers_from(vec![announcement(
        "Example Music Assistant._mass._tcp.local.",
        &[Ipv4Addr::new(192, 168, 1, 50)],
        8095,
        None,
    )]);
    assert_eq!(found[0].name, "Example Music Assistant");
}

#[test]
fn an_announcement_without_an_ipv4_address_is_left_out() {
    let found = servers_from(vec![announcement(
        "0123456789abcdef0123456789abcdef._mass._tcp.local.",
        &[],
        8095,
        Some("Music Assistant"),
    )]);
    assert_eq!(found, []);
}
