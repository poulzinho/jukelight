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

mod connecting {
    //! Spec: administration, "Admin API" ("Connect with a login", "Connect
    //! with a token", "Connecting fails"), and secrets, "A secret that
    //! can't be read" ("Stored again").

    use super::*;
    use jukelight_application::testing::FakeMusicAssistant;
    use jukelight_application::{ConnectError, Credentials, LoginError, TestError};

    fn login() -> Credentials {
        Credentials::Login {
            username: "jukelight".into(),
            password: Secret::new("example-password"),
        }
    }

    #[tokio::test]
    async fn connect_with_a_login_stores_the_created_token() {
        let world = world();
        let connection = connection(&world);
        let music_assistant = FakeMusicAssistant::default();

        let status = connection
            .connect(&music_assistant, &music_assistant, &address(), login())
            .await
            .unwrap();

        assert_eq!(status.token, TokenState::Set);
        assert_eq!(
            music_assistant.tested(),
            [Secret::new("example-created-token")]
        );
        assert_eq!(
            world.secrets.get(SecretName::MusicAssistantToken).unwrap(),
            SecretValue::Set(Secret::new("example-created-token"))
        );
        assert_eq!(world.settings.current().music_assistant(), Some(&address()));
    }

    #[tokio::test]
    async fn connect_with_a_token_tests_and_stores_it() {
        let world = world();
        let connection = connection(&world);
        let music_assistant = FakeMusicAssistant::default();

        connection
            .connect(
                &music_assistant,
                &music_assistant,
                &address(),
                Credentials::Token(Secret::new("example-pasted-token")),
            )
            .await
            .unwrap();

        assert_eq!(music_assistant.logins(), 0, "no login for a pasted token");
        assert_eq!(
            *connection.subscribe().borrow(),
            Some(connected(URL, "example-pasted-token"))
        );
    }

    #[tokio::test]
    async fn every_failure_stores_nothing() {
        for (login_result, test_result, expected) in [
            (
                Err(LoginError::WrongCredentials),
                Ok(ServerInfo2::version()),
                ConnectError::Login(LoginError::WrongCredentials),
            ),
            (
                Err(LoginError::NotAllowed),
                Ok(ServerInfo2::version()),
                ConnectError::Login(LoginError::NotAllowed),
            ),
            (
                Err(LoginError::NoAnswer),
                Ok(ServerInfo2::version()),
                ConnectError::Login(LoginError::NoAnswer),
            ),
            (
                Err(LoginError::NotMusicAssistant),
                Ok(ServerInfo2::version()),
                ConnectError::Login(LoginError::NotMusicAssistant),
            ),
            (
                Ok(Secret::new("example-created-token")),
                Err(TestError::TokenRefused),
                ConnectError::Test(TestError::TokenRefused),
            ),
        ] {
            let world = world();
            let connection = connection(&world);
            let music_assistant = FakeMusicAssistant::default();
            music_assistant.answer_login(login_result);
            music_assistant.answer_test(test_result);

            let error = connection
                .connect(&music_assistant, &music_assistant, &address(), login())
                .await
                .unwrap_err();

            assert_eq!(error.to_string(), expected.to_string());
            assert_eq!(
                connection.status().unwrap(),
                ConnectionStatus {
                    address: None,
                    token: TokenState::NotSet
                },
                "nothing stored after {expected}"
            );
        }
    }

    #[tokio::test]
    async fn stored_again_after_an_unreadable_token_by_login() {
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
        let music_assistant = FakeMusicAssistant::default();

        let status = connection
            .connect(&music_assistant, &music_assistant, &address(), login())
            .await
            .unwrap();

        assert_eq!(status.token, TokenState::Set);
    }

    /// A connect that is still waiting for Music Assistant when the admin
    /// disconnects stores nothing once it is answered.
    #[tokio::test]
    async fn a_connect_overtaken_by_a_disconnect_stores_nothing() {
        let world = world();
        let connection = std::sync::Arc::new(connection(&world));
        let music_assistant = std::sync::Arc::new(FakeMusicAssistant::default());
        music_assistant.hold_logins();

        let connecting = {
            let connection = std::sync::Arc::clone(&connection);
            let music_assistant = std::sync::Arc::clone(&music_assistant);
            tokio::spawn(async move {
                connection
                    .connect(&*music_assistant, &*music_assistant, &address(), login())
                    .await
            })
        };
        while music_assistant.logins() == 0 {
            tokio::task::yield_now().await;
        }
        connection.remove().unwrap();
        music_assistant.open();

        let result = connecting.await.unwrap();
        assert!(matches!(result, Err(ConnectError::Overtaken)), "{result:?}");
        assert_eq!(connection.status().unwrap().token, TokenState::NotSet);
        assert_eq!(world.settings.current().music_assistant(), None);
    }

    /// `ServerInfo` for the table above.
    struct ServerInfo2;
    impl ServerInfo2 {
        fn version() -> jukelight_application::ServerInfo {
            jukelight_application::ServerInfo {
                version: "2.10.6".into(),
            }
        }
    }
}
