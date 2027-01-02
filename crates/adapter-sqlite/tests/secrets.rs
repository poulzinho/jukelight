//! Spec: secrets, "Secrets encrypted at rest" and "A secret that can't be
//! read", against SQLite: what only the real file and the real cipher show.

#![allow(clippy::unwrap_used, clippy::expect_used)] // tests may panic on bad test data

use std::sync::Arc;

use jukelight_adapter_sqlite::{DATABASE_FILE, Database, EncryptedSecrets, SecretKey};
use jukelight_application::testing::contract::secret_store_contract;
use jukelight_application::{Secret, SecretName, SecretStore, SecretValue};

const TOKEN: &str = "example-token-1234567890";
const NAME: SecretName = SecretName::MusicAssistantToken;

fn open(folder: &std::path::Path, key: &SecretKey) -> EncryptedSecrets {
    EncryptedSecrets::new(Arc::new(Database::open(folder).unwrap()), key)
}

fn raw_row(folder: &std::path::Path) -> (i64, Vec<u8>, Vec<u8>) {
    rusqlite::Connection::open(folder.join(DATABASE_FILE))
        .unwrap()
        .query_row(
            "SELECT key_version, nonce, ciphertext FROM secrets WHERE name = ?1",
            [NAME.key()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap()
}

#[test]
fn sqlite_secrets_meet_the_contract() {
    let folder = tempfile::tempdir().unwrap();
    secret_store_contract(&open(folder.path(), &SecretKey::generate().unwrap()));
}

#[test]
fn the_database_alone_reveals_nothing() {
    let folder = tempfile::tempdir().unwrap();
    let secrets = open(folder.path(), &SecretKey::generate().unwrap());
    secrets.put(NAME, &Secret::new(TOKEN)).unwrap();
    drop(secrets);

    for entry in std::fs::read_dir(folder.path()).unwrap() {
        let path = entry.unwrap().path();
        let bytes = std::fs::read(&path).unwrap();
        assert!(
            !bytes.windows(TOKEN.len()).any(|w| w == TOKEN.as_bytes()),
            "the token is in {} in plain text",
            path.display()
        );
    }
    let (version, nonce, ciphertext) = raw_row(folder.path());
    assert_eq!(version, 1);
    assert_eq!(nonce.len(), 12);
    assert_eq!(ciphertext.len(), TOKEN.len() + 16, "the value and its tag");
}

#[test]
fn the_same_token_stored_twice_differs() {
    let folder = tempfile::tempdir().unwrap();
    let secrets = open(folder.path(), &SecretKey::generate().unwrap());
    secrets.put(NAME, &Secret::new(TOKEN)).unwrap();
    let first = raw_row(folder.path());
    secrets.put(NAME, &Secret::new(TOKEN)).unwrap();
    let second = raw_row(folder.path());
    assert_ne!(first.1, second.1, "a fresh nonce each time");
    assert_ne!(first.2, second.2);
}

#[test]
fn another_key_reads_unreadable() {
    let folder = tempfile::tempdir().unwrap();
    open(folder.path(), &SecretKey::generate().unwrap())
        .put(NAME, &Secret::new(TOKEN))
        .unwrap();
    let other = open(folder.path(), &SecretKey::generate().unwrap());
    assert_eq!(other.get(NAME).unwrap(), SecretValue::Unreadable);
}

#[test]
fn a_damaged_value_reads_unreadable() {
    let folder = tempfile::tempdir().unwrap();
    let key = SecretKey::from_bytes([7; 32]);
    open(folder.path(), &key)
        .put(NAME, &Secret::new(TOKEN))
        .unwrap();
    rusqlite::Connection::open(folder.path().join(DATABASE_FILE))
        .unwrap()
        .execute(
            "UPDATE secrets SET ciphertext = substr(ciphertext, 1, 4) WHERE name = ?1",
            [NAME.key()],
        )
        .unwrap();
    let secrets = open(folder.path(), &SecretKey::from_bytes([7; 32]));
    assert_eq!(secrets.get(NAME).unwrap(), SecretValue::Unreadable);
}

#[test]
fn an_unknown_key_version_reads_unreadable() {
    let folder = tempfile::tempdir().unwrap();
    open(folder.path(), &SecretKey::from_bytes([7; 32]))
        .put(NAME, &Secret::new(TOKEN))
        .unwrap();
    rusqlite::Connection::open(folder.path().join(DATABASE_FILE))
        .unwrap()
        .execute("UPDATE secrets SET key_version = 2", [])
        .unwrap();
    let secrets = open(folder.path(), &SecretKey::from_bytes([7; 32]));
    assert_eq!(secrets.get(NAME).unwrap(), SecretValue::Unreadable);
}

#[test]
fn the_same_key_reads_it_back_after_reopening() {
    let folder = tempfile::tempdir().unwrap();
    open(folder.path(), &SecretKey::from_bytes([7; 32]))
        .put(NAME, &Secret::new(TOKEN))
        .unwrap();
    let secrets = open(folder.path(), &SecretKey::from_bytes([7; 32]));
    assert_eq!(
        secrets.get(NAME).unwrap(),
        SecretValue::Set(Secret::new(TOKEN))
    );
}

#[test]
fn a_key_is_never_printed() {
    let key = SecretKey::from_bytes([7; 32]);
    assert_eq!(format!("{key:?}"), "SecretKey([redacted])");
}

/// Found in review (#70): the settings and the token are stored in one
/// transaction.
#[test]
fn settings_and_a_secret_are_stored_together() {
    use jukelight_application::{SettingsRepository, SettingsWithSecret};
    use jukelight_domain::{Settings, SettingsChange};

    let folder = tempfile::tempdir().unwrap();
    let database = Arc::new(Database::open(folder.path()).unwrap());
    let secrets = EncryptedSecrets::new(Arc::clone(&database), &SecretKey::from_bytes([7; 32]));
    let settings = Settings::default()
        .change(SettingsChange {
            music_assistant: Some(Some("http://192.168.1.50:8095".into())),
            ..SettingsChange::default()
        })
        .unwrap();

    secrets
        .save_with_secret(&settings, NAME, Some(&Secret::new(TOKEN)))
        .unwrap();
    assert_eq!(database.load().unwrap(), Some(settings.clone()));
    assert_eq!(
        secrets.get(NAME).unwrap(),
        SecretValue::Set(Secret::new(TOKEN))
    );

    secrets
        .save_with_secret(&Settings::default(), NAME, None)
        .unwrap();
    assert_eq!(database.load().unwrap(), Some(Settings::default()));
    assert_eq!(secrets.get(NAME).unwrap(), SecretValue::NotSet);

    // A failure part way rolls back both: no table for the secret.
    rusqlite::Connection::open(folder.path().join(DATABASE_FILE))
        .unwrap()
        .execute("DROP TABLE secrets", [])
        .unwrap();
    assert!(
        secrets
            .save_with_secret(&settings, NAME, Some(&Secret::new(TOKEN)))
            .is_err()
    );
    assert_eq!(database.load().unwrap(), Some(Settings::default()));
}
