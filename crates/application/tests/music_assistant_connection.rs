//! Spec: secrets, "A secret that can't be read" ("Stored again"), and the
//! stored Music Assistant connection behind configuration's "Stored
//! settings": the address in the settings, the token as a secret.

#![allow(clippy::unwrap_used, clippy::expect_used)] // tests may panic on bad test data

use std::sync::Arc;

use jukelight_application::testing::{
    InMemorySecrets, InMemorySettings, InMemorySettingsWithSecret,
};
use jukelight_application::{
    Connection, ConnectionStatus, MusicAssistantConnection, Secret, SecretName, SecretStore,
    SecretValue, SettingsService, TokenState,
};
use jukelight_domain::{MusicAssistantAddress, Settings};

const URL: &str = "http://192.168.1.50:8095";

struct World {
    settings: Arc<SettingsService>,
    secrets: Arc<InMemorySecrets>,
    store: Arc<InMemorySettingsWithSecret>,
}

fn world() -> World {
    let repository = Arc::new(InMemorySettings::default());
    let opened = SettingsService::open(Arc::clone(&repository) as _, Settings::default).unwrap();
    let secrets = Arc::new(InMemorySecrets::default());
    World {
        settings: Arc::new(opened.service),
        store: Arc::new(InMemorySettingsWithSecret::new(
            repository,
            Arc::clone(&secrets),
        )),
        secrets,
    }
}

fn connection(world: &World) -> MusicAssistantConnection {
    MusicAssistantConnection::new(
        Arc::clone(&world.settings),
        Arc::clone(&world.secrets) as Arc<dyn SecretStore>,
        Arc::clone(&world.store) as _,
    )
    .unwrap()
}

fn connected(address: &str, token: &str) -> Connection {
    Connection {
        address: MusicAssistantAddress::new(address).unwrap(),
        token: Secret::new(token),
    }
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
    assert_eq!(*connection.subscribe().borrow(), None);
}

#[test]
fn storing_a_connection_sets_the_address_and_the_token() {
    let world = world();
    let connection = connection(&world);
    let token = connection.subscribe();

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
    assert_eq!(*token.borrow(), Some(connected(URL, "example-token")));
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
    assert_eq!(*connection.subscribe().borrow(), None);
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
        *connection.subscribe().borrow(),
        Some(connected(URL, "example-token-2"))
    );
}

#[test]
fn removing_the_connection_clears_both() {
    let world = world();
    let connection = connection(&world);
    connection
        .store(&address(), &Secret::new("example-token"))
        .unwrap();
    let token = connection.subscribe();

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

/// Found in review (#70): a failed save keeps the previous connection,
/// both stored and announced.
#[test]
fn a_failed_save_keeps_the_previous_connection() {
    let world = world();
    let connection = connection(&world);
    connection
        .store(&address(), &Secret::new("example-token-a"))
        .unwrap();
    let announced = connection.subscribe();

    world.store.fail_saves(true);
    let other = MusicAssistantAddress::new("http://192.168.1.51:8095").unwrap();
    assert!(
        connection
            .store(&other, &Secret::new("example-token-b"))
            .is_err()
    );
    assert!(connection.remove().is_err());

    assert_eq!(world.settings.current().music_assistant(), Some(&address()));
    assert_eq!(
        world.secrets.get(SecretName::MusicAssistantToken).unwrap(),
        SecretValue::Set(Secret::new("example-token-a"))
    );
    assert_eq!(*announced.borrow(), Some(connected(URL, "example-token-a")));
}

/// Found in review (#70): the address and the token are announced as one
/// value, so nobody sees a new address with the old token.
#[test]
fn the_address_and_the_token_change_together() {
    let world = world();
    let connection = connection(&world);
    connection
        .store(&address(), &Secret::new("example-token-a"))
        .unwrap();
    let mut announced = connection.subscribe();
    announced.mark_unchanged();

    let other = MusicAssistantAddress::new("http://192.168.1.51:8095").unwrap();
    connection
        .store(&other, &Secret::new("example-token-b"))
        .unwrap();

    assert!(announced.has_changed().unwrap());
    assert_eq!(
        *announced.borrow_and_update(),
        Some(connected("http://192.168.1.51:8095", "example-token-b"))
    );
}
