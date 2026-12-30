//! Spec: secrets. The secret store's contract against the in-memory fake,
//! and what the secret types themselves promise.

#![allow(clippy::unwrap_used, clippy::expect_used)] // tests may panic on bad test data

use jukelight_application::testing::InMemorySecrets;
use jukelight_application::testing::contract::secret_store_contract;
use jukelight_application::{Secret, SecretName, SecretStore, SecretValue};

#[test]
fn in_memory_secrets_meet_the_contract() {
    secret_store_contract(&InMemorySecrets::default());
}

/// Spec: "Secrets never leave Jukelight".
#[test]
fn a_secret_is_never_printed() {
    let secret = Secret::new("example-token-1234567890");
    assert_eq!(format!("{secret:?}"), "[redacted]");
    assert_eq!(format!("{:?}", SecretValue::Set(secret)), "Set([redacted])");
}

#[test]
fn a_secret_name_has_a_stable_key_and_a_label() {
    assert_eq!(
        SecretName::MusicAssistantToken.key(),
        "music-assistant/token"
    );
    assert_eq!(
        SecretName::MusicAssistantToken.label(),
        "Music Assistant token"
    );
}

/// Spec: "A secret that can't be read": the fake can play an unreadable
/// value, and storing it again makes it readable.
#[test]
fn the_fake_plays_an_unreadable_secret() {
    let secrets = InMemorySecrets::default();
    secrets
        .put(
            SecretName::MusicAssistantToken,
            &Secret::new("example-token"),
        )
        .unwrap();
    secrets.make_unreadable(SecretName::MusicAssistantToken);
    assert!(matches!(
        secrets.get(SecretName::MusicAssistantToken).unwrap(),
        SecretValue::Unreadable
    ));
    secrets
        .put(
            SecretName::MusicAssistantToken,
            &Secret::new("example-token-2"),
        )
        .unwrap();
    let SecretValue::Set(secret) = secrets.get(SecretName::MusicAssistantToken).unwrap() else {
        panic!("stored again, the secret is readable");
    };
    assert_eq!(secret.expose(), "example-token-2");
}
