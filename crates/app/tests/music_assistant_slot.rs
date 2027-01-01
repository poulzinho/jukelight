//! Spec: session-music-assistant, "Following the stored connection", and
//! configuration, "Changes apply without a restart" ("New Music Assistant
//! connection", "Music Assistant disconnected"), and secrets, "Secrets
//! never leave Jukelight" ("Changed token is logged"). A test binary of its
//! own: the log capture uses a thread-local subscriber.

#![allow(clippy::unwrap_used, clippy::expect_used)] // tests may panic on bad test data

use std::io::Write;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use axum::Router;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::post;
use jukelight::supervise;
use jukelight_application::testing::{
    InMemorySecrets, InMemorySettings, InMemorySettingsWithSecret,
};
use jukelight_application::{
    MusicAssistantConnection, ProviderSlot, Secret, SecretStore, SessionProvider, SettingsService,
    SystemClock,
};
use jukelight_domain::{DeviceSnapshot, MusicAssistantAddress, Origin, PlaybackState, Settings};
use tokio::sync::watch;

const WAIT: Duration = Duration::from_secs(3);

/// A Music Assistant server on a local port that records the token of each
/// request and answers 401, which is enough to see who is asked with what.
#[derive(Clone, Default)]
struct Server {
    tokens: Arc<Mutex<Vec<String>>>,
}

impl Server {
    async fn start() -> (Self, MusicAssistantAddress) {
        let server = Self::default();
        let app = Router::new()
            .route(
                "/api",
                post(
                    |State(server): State<Server>, headers: HeaderMap| async move {
                        let token = headers
                            .get("authorization")
                            .and_then(|value| value.to_str().ok())
                            .and_then(|value| value.strip_prefix("Bearer "))
                            .unwrap_or("")
                            .to_owned();
                        server.tokens.lock().unwrap().push(token);
                        axum::http::StatusCode::UNAUTHORIZED
                    },
                ),
            )
            .with_state(server.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move { axum::serve(listener, app).await });
        let address = MusicAssistantAddress::new(&format!("http://127.0.0.1:{port}")).unwrap();
        (server, address)
    }

    fn count(&self) -> usize {
        self.tokens.lock().unwrap().len()
    }

    fn last_token(&self) -> Option<String> {
        self.tokens.lock().unwrap().last().cloned()
    }
}

/// The player playing a Music Assistant stream from this machine.
fn claimed_device() -> DeviceSnapshot {
    DeviceSnapshot {
        maker: None,
        name: "Example Player".into(),
        player_key: "aabbccddeeff".into(),
        online: true,
        state: PlaybackState::Playing,
        origin: Origin::Stream {
            url: "http://127.0.0.1:8097/flow/session1/aabbccddeeff/1/aabbccddeeff.flac".into(),
        },
        content: None,
        outputs: Vec::new(),
    }
}

struct World {
    connection: Arc<MusicAssistantConnection>,
    slots: watch::Receiver<ProviderSlot>,
    settings: Arc<SettingsService>,
}

fn world() -> World {
    let repository = Arc::new(InMemorySettings::default());
    let opened = SettingsService::open(Arc::clone(&repository) as _, Settings::default).unwrap();
    let settings = Arc::new(opened.service);
    let secrets = Arc::new(InMemorySecrets::default());
    let connection = Arc::new(
        MusicAssistantConnection::new(
            Arc::clone(&settings),
            Arc::clone(&secrets) as Arc<dyn SecretStore>,
            Arc::new(InMemorySettingsWithSecret::new(repository, secrets)),
        )
        .unwrap(),
    );
    let supervised = supervise(
        settings.subscribe(),
        connection.subscribe(),
        None,
        Arc::new(SystemClock),
    );
    World {
        connection,
        slots: supervised.providers,
        settings,
    }
}

/// Waits for a slot that differs from `previous`, then makes its provider
/// follow the claimed device, so it starts asking Music Assistant.
async fn next_provider(
    slots: &mut watch::Receiver<ProviderSlot>,
    previous: Option<&Arc<dyn SessionProvider>>,
) -> ProviderSlot {
    let slot = tokio::time::timeout(
        WAIT,
        slots.wait_for(|slot| match (slot, previous) {
            (Some(next), Some(previous)) => !Arc::ptr_eq(next, previous),
            (next, previous) => next.is_some() != previous.is_some(),
        }),
    )
    .await
    .expect("the slot changes")
    .unwrap()
    .clone();
    if let Some(provider) = &slot {
        provider.follow(&claimed_device());
    }
    slot
}

async fn until(what: &str, done: impl Fn() -> bool) {
    tokio::time::timeout(WAIT, async {
        while !done() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("never: {what}"));
}

#[tokio::test]
async fn no_connection_means_no_provider() {
    let world = world();
    assert!(world.slots.borrow().is_none());
}

#[tokio::test]
async fn a_connection_replaced_sends_requests_only_to_the_new_one() {
    let mut world = world();
    let (first, first_address) = Server::start().await;
    let (second, second_address) = Server::start().await;

    world
        .connection
        .store(&first_address, &Secret::new("example-token-a"))
        .unwrap();
    let old = next_provider(&mut world.slots, None).await.unwrap();
    until("the first server is asked", || first.count() > 0).await;
    assert_eq!(first.last_token().as_deref(), Some("example-token-a"));
    let old_weak: Weak<dyn SessionProvider> = Arc::downgrade(&old);

    world
        .connection
        .store(&second_address, &Secret::new("example-token-b"))
        .unwrap();
    let new = next_provider(&mut world.slots, Some(&old)).await.unwrap();
    drop(old);
    until("the second server is asked", || second.count() > 0).await;
    assert_eq!(second.last_token().as_deref(), Some("example-token-b"));
    assert!(
        !second
            .tokens
            .lock()
            .unwrap()
            .iter()
            .any(|t| t == "example-token-a"),
        "the new server never gets the old token"
    );
    assert!(new.claims(&claimed_device()));

    until("the old provider is gone", || old_weak.upgrade().is_none()).await;
    let asked = first.count();
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(first.count(), asked, "the first server is no longer asked");
}

#[tokio::test]
async fn a_token_replaced_is_sent_next() {
    let mut world = world();
    let (server, address) = Server::start().await;
    world
        .connection
        .store(&address, &Secret::new("example-token-a"))
        .unwrap();
    let old = next_provider(&mut world.slots, None).await.unwrap();
    until("the server is asked", || server.count() > 0).await;

    world
        .connection
        .store(&address, &Secret::new("example-token-b"))
        .unwrap();
    let _new = next_provider(&mut world.slots, Some(&old)).await;
    drop(old);
    until("the new token is sent", || {
        server.last_token().as_deref() == Some("example-token-b")
    })
    .await;
}

#[tokio::test]
async fn disconnecting_stops_the_requests() {
    let mut world = world();
    let (server, address) = Server::start().await;
    world
        .connection
        .store(&address, &Secret::new("example-token-a"))
        .unwrap();
    let old = next_provider(&mut world.slots, None).await.unwrap();
    until("the server is asked", || server.count() > 0).await;
    let old_weak = Arc::downgrade(&old);

    world.connection.remove().unwrap();
    assert!(next_provider(&mut world.slots, Some(&old)).await.is_none());
    drop(old);

    until("the old provider is gone", || old_weak.upgrade().is_none()).await;
    let asked = server.count();
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(server.count(), asked, "Music Assistant is no longer asked");
}

/// Found in review (#70): the race itself. The stored address changes
/// first and the supervisor runs before the token follows; it must build no
/// provider for the new address, so the new server never gets the old token.
#[tokio::test]
async fn a_new_address_alone_never_gets_the_old_token() {
    let mut world = world();
    let (first, first_address) = Server::start().await;
    let (second, second_address) = Server::start().await;
    world
        .connection
        .store(&first_address, &Secret::new("example-token-a"))
        .unwrap();
    let old = next_provider(&mut world.slots, None).await.unwrap();
    until("the first server is asked", || first.count() > 0).await;

    world
        .settings
        .change(jukelight_domain::SettingsChange {
            music_assistant: Some(Some(second_address.as_str().to_owned())),
            ..jukelight_domain::SettingsChange::default()
        })
        .unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;

    let current = world.slots.borrow().clone().expect("still a provider");
    assert!(
        Arc::ptr_eq(&current, &old),
        "no provider for the address alone"
    );
    assert_eq!(second.count(), 0, "the new server is not asked");

    world
        .connection
        .store(&second_address, &Secret::new("example-token-b"))
        .unwrap();
    let _new = next_provider(&mut world.slots, Some(&old)).await;
    until("the second server is asked", || second.count() > 0).await;
    assert!(
        second
            .tokens
            .lock()
            .unwrap()
            .iter()
            .all(|t| t == "example-token-b"),
        "the new server only ever gets its own token"
    );
}

/// A Music Assistant server that answers `players/get` only after a
/// while, with a real answer, so a poll would go on to its next request.
#[derive(Clone, Default)]
struct SlowServer {
    commands: Arc<Mutex<Vec<String>>>,
}

impl SlowServer {
    async fn start() -> (Self, MusicAssistantAddress) {
        let server = Self::default();
        let app = Router::new()
            .route(
                "/api",
                post(
                    |State(server): State<SlowServer>, body: axum::Json<serde_json::Value>| async move {
                        let command = body["command"].as_str().unwrap_or_default().to_owned();
                        server.commands.lock().unwrap().push(command.clone());
                        let file = match command.as_str() {
                            "players/get" => {
                                tokio::time::sleep(Duration::from_millis(1500)).await;
                                "player.json"
                            }
                            "player_queues/get" => "queue.json",
                            "player_queues/items" => "items.json",
                            _ => "providers.json",
                        };
                        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                            .join("../adapter-music-assistant/tests/fixtures/qobuz")
                            .join(file);
                        std::fs::read_to_string(path).unwrap()
                    },
                ),
            )
            .with_state(server.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move { axum::serve(listener, app).await });
        let address = MusicAssistantAddress::new(&format!("http://127.0.0.1:{port}")).unwrap();
        (server, address)
    }
}

/// Found in review (#70): a disconnect stops a poll that is waiting for an
/// answer, so nothing more is asked once the answer arrives.
#[tokio::test]
async fn a_disconnect_stops_a_running_poll() {
    let mut world = world();
    let (server, address) = SlowServer::start().await;
    world
        .connection
        .store(&address, &Secret::new("example-token-a"))
        .unwrap();
    let old = next_provider(&mut world.slots, None).await.unwrap();
    until("the slow request is under way", || {
        !server.commands.lock().unwrap().is_empty()
    })
    .await;

    world.connection.remove().unwrap();
    assert!(next_provider(&mut world.slots, Some(&old)).await.is_none());
    drop(old);
    tokio::time::sleep(Duration::from_millis(2500)).await;

    assert_eq!(
        *server.commands.lock().unwrap(),
        vec!["players/get".to_owned()],
        "nothing is asked after the disconnect"
    );
}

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

    let mut world = world();
    let (_server, address) = Server::start().await;
    world
        .connection
        .store(&address, &Secret::new("example-token-1234567890"))
        .unwrap();
    let _provider = next_provider(&mut world.slots, None).await;
    world.connection.remove().unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;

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
