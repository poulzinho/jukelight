//! Spec: secrets, "The secret key": from `JUKELIGHT_SECRET_KEY`, or from
//! `secret.key` in the data folder, created on the first start.

#![allow(clippy::unwrap_used, clippy::expect_used)] // tests may panic on bad test data

use std::collections::HashMap;
use std::path::Path;

use jukelight::config::Config;
use jukelight::settings::{self, Message};
use jukelight_application::{Secret, SecretName, SecretStore, SecretValue};

/// 32 bytes of 7, in standard base64.
const EXAMPLE_KEY: &str = "BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc=";

fn config(data_dir: &Path, pairs: &[(&str, &str)]) -> Config {
    let mut env: HashMap<String, String> = pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    env.insert("DATA_DIR".into(), data_dir.display().to_string());
    Config::from_lookup(|key| env.get(key).cloned()).unwrap()
}

#[test]
fn first_start_without_a_key() {
    let folder = tempfile::tempdir().unwrap();
    drop(settings::open(&config(folder.path(), &[])).unwrap());

    let key_file = folder.path().join("secret.key");
    assert_eq!(std::fs::read(&key_file).unwrap().len(), 32);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&key_file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "only its owner reads and writes it");
    }
}

#[test]
fn the_key_file_is_kept_across_starts() {
    let folder = tempfile::tempdir().unwrap();
    let opened = settings::open(&config(folder.path(), &[])).unwrap();
    opened
        .secrets
        .put(
            SecretName::MusicAssistantToken,
            &Secret::new("example-token"),
        )
        .unwrap();
    let key = std::fs::read(folder.path().join("secret.key")).unwrap();
    drop(opened);

    let opened = settings::open(&config(folder.path(), &[])).unwrap();
    assert_eq!(
        std::fs::read(folder.path().join("secret.key")).unwrap(),
        key
    );
    assert_eq!(
        opened.secrets.get(SecretName::MusicAssistantToken).unwrap(),
        SecretValue::Set(Secret::new("example-token"))
    );
}

#[test]
fn key_from_the_environment() {
    let folder = tempfile::tempdir().unwrap();
    let with_key = [("JUKELIGHT_SECRET_KEY", EXAMPLE_KEY)];
    let opened = settings::open(&config(folder.path(), &with_key)).unwrap();
    opened
        .secrets
        .put(
            SecretName::MusicAssistantToken,
            &Secret::new("example-token"),
        )
        .unwrap();
    drop(opened);
    assert!(!folder.path().join("secret.key").exists());

    let opened = settings::open(&config(folder.path(), &with_key)).unwrap();
    assert_eq!(
        opened.secrets.get(SecretName::MusicAssistantToken).unwrap(),
        SecretValue::Set(Secret::new("example-token"))
    );
}

#[test]
fn unusable_key_in_the_environment() {
    for value in ["not-a-key", "BwcHBwcH"] {
        let error =
            Config::from_lookup(|key| (key == "JUKELIGHT_SECRET_KEY").then(|| value.to_owned()))
                .unwrap_err()
                .to_string();
        assert!(error.contains("JUKELIGHT_SECRET_KEY"), "{error}");
        assert!(!error.contains(value), "the key is in the message: {error}");
    }
}

#[test]
fn a_damaged_key_file() {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("secret.key"), b"12345").unwrap();
    let error = settings::open(&config(folder.path(), &[]))
        .err()
        .expect("a damaged key file stops the start")
        .to_string();
    assert!(error.contains("secret.key"), "{error}");
}

#[cfg(unix)]
#[test]
fn a_key_file_others_can_read_is_reported() {
    use std::os::unix::fs::PermissionsExt;
    let folder = tempfile::tempdir().unwrap();
    drop(settings::open(&config(folder.path(), &[])).unwrap());
    let key_file = folder.path().join("secret.key");
    std::fs::set_permissions(&key_file, std::fs::Permissions::from_mode(0o644)).unwrap();

    let opened = settings::open(&config(folder.path(), &[])).unwrap();
    assert!(
        opened.messages.iter().any(|message| matches!(
            message,
            Message::Warn(text) if text.contains("secret.key") && text.contains("others")
        )),
        "{:?}",
        opened.messages
    );
}

/// Spec: secrets, "A secret that can't be read" ("Another key").
#[test]
fn another_key_makes_the_token_unreadable_and_says_so() {
    let folder = tempfile::tempdir().unwrap();
    let opened = settings::open(&config(
        folder.path(),
        &[("JUKELIGHT_SECRET_KEY", EXAMPLE_KEY)],
    ))
    .unwrap();
    opened
        .secrets
        .put(
            SecretName::MusicAssistantToken,
            &Secret::new("example-token-1234567890"),
        )
        .unwrap();
    drop(opened);

    // 32 bytes of 8.
    let other = "CAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAg=";
    let opened =
        settings::open(&config(folder.path(), &[("JUKELIGHT_SECRET_KEY", other)])).unwrap();

    assert_eq!(
        opened.secrets.get(SecretName::MusicAssistantToken).unwrap(),
        SecretValue::Unreadable
    );
    let warning = opened
        .messages
        .iter()
        .find_map(|message| match message {
            Message::Warn(text) if text.contains("Music Assistant token") => Some(text.clone()),
            _ => None,
        })
        .expect("a warning about the token");
    assert!(warning.contains("can't be read"), "{warning}");
    assert!(!warning.contains("example-token"), "{warning}");
}
