//! Spec: configuration, "Import from the environment once", "Stored
//! settings" ("Defaults on a fresh start"), and "Settings that stay in the
//! environment" ("Fake player", "Unusable data folder").

#![allow(clippy::unwrap_used, clippy::expect_used)] // tests may panic on bad test data

use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use jukelight::config::Config;
use jukelight::settings::{self, Message};
use jukelight_domain::{PlayerAddress, Settings};

fn config(data_dir: &Path, pairs: &[(&str, &str)]) -> Config {
    let mut env: HashMap<String, String> = pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    env.insert("DATA_DIR".into(), data_dir.display().to_string());
    Config::from_lookup(|key| env.get(key).cloned()).unwrap()
}

#[test]
fn an_existing_install_upgrades() {
    let folder = tempfile::tempdir().unwrap();
    let opened = settings::open(&config(
        folder.path(),
        &[
            ("BLUOS_HOST", "192.168.1.40"),
            ("DISPLAY_GRACE_MINUTES", "5"),
        ],
    ))
    .unwrap();

    let current = opened.service.current();
    assert_eq!(
        current.player(),
        Some(&PlayerAddress::new("192.168.1.40", 11000).unwrap())
    );
    assert_eq!(current.grace(), Duration::from_mins(5));
    assert!(matches!(&opened.messages[0], Message::Info(m) if m.starts_with("imported")));
}

#[test]
fn the_environment_changes_after_the_import() {
    let folder = tempfile::tempdir().unwrap();
    drop(settings::open(&config(folder.path(), &[("BLUOS_HOST", "192.168.1.40")])).unwrap());

    let opened = settings::open(&config(folder.path(), &[("BLUOS_HOST", "192.168.1.41")])).unwrap();

    assert_eq!(
        opened.service.current().player().unwrap().host(),
        "192.168.1.40"
    );
    assert_eq!(
        opened.messages,
        [Message::Warn(
            "BLUOS_HOST is set but ignored; change the player in the admin app".into()
        )]
    );
}

#[test]
fn invalid_value_at_import() {
    let folder = tempfile::tempdir().unwrap();
    let opened =
        settings::open(&config(folder.path(), &[("DISPLAY_GRACE_MINUTES", "abc")])).unwrap();

    assert_eq!(opened.service.current().grace(), Duration::from_mins(10));
    assert!(
        opened
            .messages
            .iter()
            .any(|m| matches!(m, Message::Warn(w) if w.starts_with("DISPLAY_GRACE_MINUTES")))
    );
}

#[test]
fn defaults_on_a_fresh_start() {
    let folder = tempfile::tempdir().unwrap();
    let opened = settings::open(&config(folder.path(), &[])).unwrap();
    assert_eq!(opened.service.current(), Settings::default());
}

#[test]
fn fake_player_leaves_the_stored_player() {
    let folder = tempfile::tempdir().unwrap();
    drop(settings::open(&config(folder.path(), &[("BLUOS_HOST", "192.168.1.40")])).unwrap());

    let opened = settings::open(&config(
        folder.path(),
        &[("JUKELIGHT_DEVICE", "fake:playing-with-queue")],
    ))
    .unwrap();

    assert_eq!(
        opened.service.current().player().unwrap().host(),
        "192.168.1.40"
    );
}

#[test]
fn unusable_data_folder() {
    let folder = tempfile::tempdir().unwrap();
    let missing = folder.path().join("missing");
    let error = settings::open(&config(&missing, &[]))
        .err()
        .unwrap()
        .to_string();
    assert!(error.starts_with("DATA_DIR: "), "{error}");
    assert!(error.contains("missing"), "{error}");
}
