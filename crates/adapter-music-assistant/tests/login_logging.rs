//! Spec: session-music-assistant, "Token handling" ("Failed login is
//! logged"). A test binary of its own: the log capture uses a thread-local
//! subscriber.

#![allow(clippy::unwrap_used, clippy::expect_used)] // tests may panic on bad test data

#[path = "support/auth.rs"]
mod auth;

use std::io::Write;
use std::sync::{Arc, Mutex};

use auth::*;
use jukelight_adapter_music_assistant::MusicAssistantClient;
use jukelight_application::{MusicAssistantLogin, Secret};

#[derive(Clone, Default)]
struct Logs(Arc<Mutex<Vec<u8>>>);

impl Write for Logs {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[tokio::test(flavor = "current_thread")]
async fn a_failed_login_logs_neither_the_password_nor_a_token() {
    let logs = Logs::default();
    let writer = logs.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);

    let server = AuthServer::start(Behaviour::default()).await;
    let client = MusicAssistantClient::new();
    let wrong = "wrong-password-0123456789";
    client
        .create_token(&server.address, USERNAME, &Secret::new(wrong))
        .await
        .unwrap_err();
    let refusing = AuthServer::start(Behaviour {
        refuse_token_creation: true,
        ..Behaviour::default()
    })
    .await;
    client
        .create_token(&refusing.address, USERNAME, &Secret::new(PASSWORD))
        .await
        .unwrap_err();

    // Jukelight's own lines; the HTTP library's TRACE lines name the
    // test server's local address, which is none of Jukelight's doing.
    let text: String = String::from_utf8(logs.0.lock().unwrap().clone())
        .unwrap()
        .lines()
        .filter(|line| line.contains("jukelight_"))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains("Music Assistant"), "nothing logged: {text}");
    for secret in [wrong, PASSWORD, SESSION_TOKEN, LONG_LIVED_TOKEN] {
        assert!(!text.contains(secret), "a secret is in the log: {text}");
    }
    assert!(
        !text.contains("127.0.0.1"),
        "the address is in the log: {text}"
    );
}
