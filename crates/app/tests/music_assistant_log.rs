//! Spec: secrets, "Secrets never leave Jukelight" ("Changed token is
//! logged"). A test binary of its own: the log capture uses a thread-local
//! subscriber, and `tracing` caches across threads whether a log line is
//! wanted, so another test reaching the same line first could hide it.

#![allow(clippy::unwrap_used, clippy::expect_used)] // tests may panic on bad test data

use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use jukelight::supervise;
use jukelight_application::testing::{
    InMemorySecrets, InMemorySettings, InMemorySettingsWithSecret,
};
use jukelight_application::{
    MusicAssistantConnection, Secret, SecretStore, SettingsService, SystemClock,
};
use jukelight_domain::{MusicAssistantAddress, Settings};

/// Collects log output in memory.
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

// Single-threaded, so the supervisor's task logs to this test's subscriber.
#[tokio::test(flavor = "current_thread")]
async fn a_changed_token_is_logged_by_name_only() {
    let logs = Logs::default();
    let writer = logs.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);

    let repository = Arc::new(InMemorySettings::default());
    let opened = SettingsService::open(Arc::clone(&repository) as _, Settings::default).unwrap();
    let settings = Arc::new(opened.service);
    let secrets = Arc::new(InMemorySecrets::default());
    let connection = MusicAssistantConnection::new(
        Arc::clone(&settings),
        Arc::clone(&secrets) as Arc<dyn SecretStore>,
        Arc::new(InMemorySettingsWithSecret::new(repository, secrets)),
    )
    .unwrap();
    let mut slots = supervise(
        settings.subscribe(),
        connection.subscribe(),
        None,
        Arc::new(SystemClock),
    )
    .providers;

    // Nothing listens there: the provider never gets a claimed device.
    let address = MusicAssistantAddress::new("http://127.0.0.1:9").unwrap();
    connection
        .store(&address, &Secret::new("example-token-1234567890"))
        .unwrap();
    tokio::time::timeout(Duration::from_secs(3), slots.wait_for(Option::is_some))
        .await
        .unwrap()
        .unwrap();
    connection.remove().unwrap();
    tokio::time::timeout(Duration::from_secs(3), slots.wait_for(Option::is_none))
        .await
        .unwrap()
        .unwrap();

    let text = String::from_utf8(logs.0.lock().unwrap().clone()).unwrap();
    assert!(text.contains("Music Assistant token changed"), "{text}");
    assert!(
        !text.contains("example-token"),
        "the token is in the log: {text}"
    );
    assert!(
        !text.contains("127.0.0.1"),
        "the address is in the log: {text}"
    );
}
