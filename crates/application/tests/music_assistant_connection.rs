//! Spec: secrets, "A secret that can't be read" ("Stored again"), and the
//! stored Music Assistant connection behind configuration's "Stored
//! settings": the address in the settings, the token as a secret.

#![allow(clippy::unwrap_used, clippy::expect_used)] // tests may panic on bad test data

use std::sync::Arc;

use jukelight_application::testing::{InMemorySecrets, InMemorySettings};
use jukelight_application::{
    ConnectionStatus, MusicAssistantConnection, Secret, SecretName, SecretStore, SecretValue,
    SettingsService, TokenState,
};
use jukelight_domain::{MusicAssistantAddress, Settings};

const URL: &str = "http://192.168.1.50:8095";

struct World {
    settings: Arc<SettingsService>,
    secrets: Arc<InMemorySecrets>,
}

fn world() -> World {
    let opened =
        SettingsService::open(Arc::new(InMemorySettings::default()), Settings::default).unwrap();
    World {
        settings: Arc::new(opened.service),
        secrets: Arc::new(InMemorySecrets::default()),
    }
}

fn connection(world: &World) -> MusicAssistantConnection {
    MusicAssistantConnection::new(
        Arc::clone(&world.settings),
        Arc::clone(&world.secrets) as Arc<dyn SecretStore>,
    )
    .unwrap()
}

fn address() -> MusicAssistantAddress {
    MusicAssistantAddress::new(URL).unwrap()
}

#[test]
fn nothing_connected_at_first() {
    let world = world();
    let connection = connection(&world);
    assert_eq!(
        connection.status().unwrap(),
        ConnectionStatus {
            address: None,
            token: TokenState::NotSet
        }
    );
    assert_eq!(*connection.subscribe_token().borrow(), None);
}

#[test]
fn storing_a_connection_sets_the_address_and_the_token() {
    let world = world();
    let connection = connection(&world);
    let token = connection.subscribe_token();

    let status = connection
        .store(&address(), &Secret::new("example-token"))
        .unwrap();

    assert_eq!(
        status,
        ConnectionStatus {
            address: Some(address()),
            token: TokenState::Set
        }
    );
    assert_eq!(world.settings.current().music_assistant(), Some(&address()));
    assert_eq!(
        world.secrets.get(SecretName::MusicAssistantToken).unwrap(),
        SecretValue::Set(Secret::new("example-token"))
    );
    assert_eq!(*token.borrow(), Some(Secret::new("example-token")));
}

#[test]
fn an_unreadable_token_is_reported_and_not_used() {
    let world = world();
    world
        .secrets
        .put(
            SecretName::MusicAssistantToken,
            &Secret::new("example-token"),
        )
        .unwrap();
    world
        .secrets
        .make_unreadable(SecretName::MusicAssistantToken);

    let connection = connection(&world);

    assert_eq!(connection.status().unwrap().token, TokenState::Unreadable);
    assert_eq!(*connection.subscribe_token().borrow(), None);
}

#[test]
fn stored_again_after_an_unreadable_token() {
    let world = world();
    world
        .secrets
        .put(
            SecretName::MusicAssistantToken,
            &Secret::new("example-token"),
        )
        .unwrap();
    world
        .secrets
        .make_unreadable(SecretName::MusicAssistantToken);
    let connection = connection(&world);

    let status = connection
        .store(&address(), &Secret::new("example-token-2"))
        .unwrap();

    assert_eq!(status.token, TokenState::Set);
    assert_eq!(
        *connection.subscribe_token().borrow(),
        Some(Secret::new("example-token-2"))
    );
}

#[test]
fn removing_the_connection_clears_both() {
    let world = world();
    let connection = connection(&world);
    connection
        .store(&address(), &Secret::new("example-token"))
        .unwrap();
    let token = connection.subscribe_token();

    let status = connection.remove().unwrap();

    assert_eq!(
        status,
        ConnectionStatus {
            address: None,
            token: TokenState::NotSet
        }
    );
    assert_eq!(world.settings.current().music_assistant(), None);
    assert_eq!(
        world.secrets.get(SecretName::MusicAssistantToken).unwrap(),
        SecretValue::NotSet
    );
    assert_eq!(*token.borrow(), None);
}

#[test]
fn a_status_never_prints_the_token() {
    let world = world();
    let connection = connection(&world);
    let status = connection
        .store(&address(), &Secret::new("example-token-1234567890"))
        .unwrap();
    assert!(!format!("{status:?}").contains("example-token-1234567890"));
}
