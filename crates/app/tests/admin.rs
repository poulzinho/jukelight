//! Spec: administration, "Remove the admin" (`jukelight reset-admin`);
//! published-api, "Setup state for the kiosk" (the addresses).

#![allow(clippy::unwrap_used, clippy::expect_used)] // tests may panic on bad test data

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use jukelight::{admin_addresses, reset_admin};
use jukelight_adapter_sqlite::Database;
use jukelight_application::{AdminAccount, AdminRepository, NewSession, SettingsRepository};
use jukelight_domain::{Settings, SettingsChange, Timestamp};

#[test]
fn reset_admin_removes_the_admin_and_keeps_the_settings() {
    let folder = tempfile::tempdir().unwrap();
    let database = Database::open(folder.path()).unwrap();
    let settings = Settings::default()
        .change(SettingsChange {
            player: Some(Some(("192.168.1.40".into(), 11000))),
            ..SettingsChange::default()
        })
        .unwrap();
    database.save(&settings).unwrap();
    database
        .create_admin(
            &AdminAccount {
                id: "example-id".into(),
                username: "admin".into(),
                password_hash: "example-hash".into(),
            },
            &NewSession {
                token_hash: "example-session-hash".into(),
                expires_at: Timestamp::from_millis(u64::MAX / 2),
            },
        )
        .unwrap();
    drop(database);

    let message = reset_admin(folder.path()).unwrap();

    let database = Database::open(folder.path()).unwrap();
    assert_eq!(database.admin().unwrap(), None);
    assert_eq!(database.session("example-session-hash").unwrap(), None);
    assert_eq!(database.load().unwrap(), Some(settings));
    assert!(message.contains("admin app"), "{message}");
}

#[test]
fn reset_admin_without_an_admin() {
    let folder = tempfile::tempdir().unwrap();
    let message = reset_admin(folder.path()).unwrap();
    assert!(message.contains("no admin"), "{message}");
}

#[test]
fn reset_admin_in_a_missing_folder() {
    let folder = tempfile::tempdir().unwrap();
    let error = reset_admin(&folder.path().join("missing")).unwrap_err();
    assert!(error.to_string().starts_with("DATA_DIR: "), "{error}");
}

#[test]
fn addresses_from_the_host_name_and_private_addresses() {
    let addresses = admin_addresses(
        Some("jukelight"),
        &[
            IpAddr::V4(Ipv4Addr::new(192, 168, 1, 10)),
            IpAddr::V4(Ipv4Addr::LOCALHOST),
            IpAddr::V4(Ipv4Addr::new(192, 168, 1, 5)),
            IpAddr::V4(Ipv4Addr::UNSPECIFIED),
            IpAddr::V6(Ipv6Addr::LOCALHOST),
            IpAddr::V4(Ipv4Addr::new(192, 168, 1, 10)),
        ],
        8080,
    );
    assert_eq!(
        addresses,
        [
            "http://jukelight.local:8080/admin",
            "http://192.168.1.5:8080/admin",
            "http://192.168.1.10:8080/admin",
        ]
    );
}

#[test]
fn a_host_name_with_a_domain() {
    let addresses = admin_addresses(Some("kiosk.example.lan\n"), &[], 9090);
    assert_eq!(addresses, ["http://kiosk.local:9090/admin"]);
}

#[test]
fn no_usable_host_name() {
    for name in [None, Some(""), Some("localhost")] {
        assert_eq!(
            admin_addresses(name, &[IpAddr::V4(Ipv4Addr::new(192, 168, 1, 5))], 8080),
            ["http://192.168.1.5:8080/admin"]
        );
    }
}
