//! Spec: session-music-assistant, "Logging in to create a token" and
//! "Testing a connection", against recorded answers of Music Assistant
//! 2.10.6 (`fixtures/auth/`).

#![allow(clippy::unwrap_used, clippy::expect_used)] // tests may panic on bad test data

#[path = "support/auth.rs"]
mod auth;

use std::time::Duration;

use auth::*;
use jukelight_adapter_music_assistant::MusicAssistantClient;
use jukelight_application::{
    LoginError, MusicAssistantLogin, MusicAssistantProbe, Secret, ServerInfo, TestError,
};

fn client() -> MusicAssistantClient {
    MusicAssistantClient::new()
}

mod logging_in {
    use super::*;

    #[tokio::test]
    async fn login_works() {
        let server = AuthServer::start(Behaviour::default()).await;

        let token = client()
            .create_token(&server.address, USERNAME, &Secret::new(PASSWORD))
            .await
            .unwrap();

        assert_eq!(token, Secret::new(LONG_LIVED_TOKEN));
        let create = server
            .requests()
            .into_iter()
            .find(|(path, _, body)| path == "/api" && body["command"] == "auth/token/create")
            .expect("a token was created");
        assert_eq!(
            create.1.as_deref(),
            Some(SESSION_TOKEN),
            "with the login's session"
        );
        assert_eq!(create.2["args"]["name"], "Jukelight");
    }

    #[tokio::test]
    async fn wrong_password() {
        let server = AuthServer::start(Behaviour::default()).await;
        let result = client()
            .create_token(&server.address, USERNAME, &Secret::new("wrong-password"))
            .await;
        assert_eq!(result, Err(LoginError::WrongCredentials));
        assert!(
            !server
                .requests()
                .iter()
                .any(|(_, _, body)| body["command"] == "auth/token/create"),
            "no token is asked for"
        );
    }

    #[tokio::test]
    async fn token_creation_refused() {
        let server = AuthServer::start(Behaviour {
            refuse_token_creation: true,
            ..Behaviour::default()
        })
        .await;
        let result = client()
            .create_token(&server.address, USERNAME, &Secret::new(PASSWORD))
            .await;
        assert_eq!(result, Err(LoginError::NotAllowed));
    }

    #[tokio::test]
    async fn nothing_answers() {
        let result = client()
            .create_token(&nothing_listening().await, USERNAME, &Secret::new(PASSWORD))
            .await;
        assert_eq!(result, Err(LoginError::NoAnswer));
    }

    #[tokio::test]
    async fn something_else_answers() {
        let server = AuthServer::start(Behaviour {
            not_music_assistant: true,
            ..Behaviour::default()
        })
        .await;
        let result = client()
            .create_token(&server.address, USERNAME, &Secret::new(PASSWORD))
            .await;
        assert_eq!(result, Err(LoginError::NotMusicAssistant));
        assert!(
            !server
                .requests()
                .iter()
                .any(|(path, _, _)| path == "/auth/login"),
            "the password isn't sent to something that isn't Music Assistant"
        );
    }
}

mod testing_a_connection {
    use super::*;

    #[tokio::test]
    async fn works() {
        let server = AuthServer::start(Behaviour::default()).await;
        let info = client()
            .test(&server.address, &Secret::new(LONG_LIVED_TOKEN))
            .await
            .unwrap();
        assert_eq!(
            info,
            ServerInfo {
                version: "2.10.6".into()
            }
        );
    }

    #[tokio::test]
    async fn nothing_answers() {
        let result = client()
            .test(&nothing_listening().await, &Secret::new(LONG_LIVED_TOKEN))
            .await;
        assert_eq!(result, Err(TestError::NoAnswer));
    }

    #[tokio::test]
    async fn something_else_answers() {
        let server = AuthServer::start(Behaviour {
            not_music_assistant: true,
            ..Behaviour::default()
        })
        .await;
        let result = client()
            .test(&server.address, &Secret::new(LONG_LIVED_TOKEN))
            .await;
        assert_eq!(result, Err(TestError::NotMusicAssistant));
    }

    #[tokio::test]
    async fn token_refused() {
        let server = AuthServer::start(Behaviour::default()).await;
        let result = client()
            .test(&server.address, &Secret::new("wrong-token"))
            .await;
        assert_eq!(result, Err(TestError::TokenRefused));
    }

    #[tokio::test]
    async fn a_redirect_is_not_followed() {
        let elsewhere = AuthServer::start(Behaviour::default()).await;
        let server = AuthServer::start(Behaviour {
            redirect_to: Some(format!("{}/info", elsewhere.address.as_str())),
            ..Behaviour::default()
        })
        .await;
        let result = client()
            .test(&server.address, &Secret::new(LONG_LIVED_TOKEN))
            .await;
        assert_eq!(result, Err(TestError::NotMusicAssistant));
        assert!(
            elsewhere.requests().is_empty(),
            "nothing reaches the other server"
        );
    }

    #[tokio::test]
    async fn a_slow_answer_counts_as_none() {
        let server = AuthServer::start(Behaviour {
            delay: Some(Duration::from_millis(800)),
            ..Behaviour::default()
        })
        .await;
        let result = MusicAssistantClient::with_timeout(Duration::from_millis(200))
            .test(&server.address, &Secret::new(LONG_LIVED_TOKEN))
            .await;
        assert_eq!(result, Err(TestError::NoAnswer));
    }

    #[test]
    fn the_timeout_is_5_seconds() {
        assert_eq!(MusicAssistantClient::TIMEOUT, Duration::from_secs(5));
    }

    /// Found in review (#71): a body that stalls past the timeout is no
    /// answer, not something else answering.
    #[tokio::test]
    async fn a_stalled_body_counts_as_no_answer() {
        let server = AuthServer::start(Behaviour {
            stall_body: true,
            ..Behaviour::default()
        })
        .await;
        let client = MusicAssistantClient::with_timeout(Duration::from_millis(200));
        assert_eq!(
            client
                .test(&server.address, &Secret::new(LONG_LIVED_TOKEN))
                .await,
            Err(TestError::NoAnswer)
        );
        assert_eq!(
            client
                .create_token(&server.address, USERNAME, &Secret::new(PASSWORD))
                .await,
            Err(LoginError::NoAnswer)
        );
    }
}
