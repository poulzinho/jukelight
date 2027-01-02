//! Spec: configuration, "Changes apply without a restart" ("New player
//! address"): the supervisor builds a device monitor for the new address,
//! and the old player is no longer asked.

#![allow(clippy::unwrap_used, clippy::expect_used)] // tests may panic on bad test data

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use axum::Router;
use axum::extract::{RawQuery, State};
use axum::routing::get;
use jukelight::supervise;
use jukelight_application::testing::InMemorySettings;
use jukelight_application::{PlayerMonitor, SettingsService, SystemClock};
use jukelight_domain::{PlayerSnapshot, Settings, SettingsChange};
use tokio::sync::watch;

const FIXTURE: &str = "qobuz-native-playing";

/// A BluOS player on a local port, named `name`, counting its requests.
#[derive(Clone)]
struct Player {
    name: &'static str,
    requests: Arc<AtomicUsize>,
}

fn fixture(file: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../adapter-bluos/tests/fixtures")
        .join(FIXTURE)
        .join(file);
    std::fs::read_to_string(path).unwrap()
}

async fn status(State(player): State<Player>, RawQuery(query): RawQuery) -> String {
    player.requests.fetch_add(1, Ordering::Relaxed);
    let body = fixture("status.xml");
    let etag = body
        .split("etag=\"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .unwrap_or("")
        .to_owned();
    // A long-poll for an unchanged status waits a little, then answers.
    if query.is_some_and(|q| q.contains(&format!("etag={etag}"))) {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    body
}

async fn sync_status(State(player): State<Player>) -> String {
    player.requests.fetch_add(1, Ordering::Relaxed);
    let body = fixture("syncstatus.xml");
    let original = body
        .split(" name=\"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .unwrap()
        .to_owned();
    body.replacen(
        &format!(" name=\"{original}\""),
        &format!(" name=\"{}\"", player.name),
        1,
    )
}

async fn start_player(name: &'static str) -> (Player, u16) {
    let player = Player {
        name,
        requests: Arc::new(AtomicUsize::new(0)),
    };
    let app = Router::new()
        .route("/Status", get(status))
        .route("/SyncStatus", get(sync_status))
        .route("/Playlist", get(|| async { fixture("playlist.xml") }))
        .with_state(player.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (player, port)
}

fn player_at(port: u16) -> SettingsChange {
    SettingsChange {
        player: Some(Some(("127.0.0.1".into(), port))),
        ..SettingsChange::default()
    }
}

async fn wait_for_name(published: &mut watch::Receiver<PlayerSnapshot>, name: &str) {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if published.borrow_and_update().player_name == name {
                return;
            }
            published.changed().await.unwrap();
        }
    })
    .await
    .unwrap_or_else(|_| panic!("never followed {name}"));
}

#[tokio::test]
async fn new_player_address() {
    let (old, old_port) = start_player("Example Player").await;
    let (_new, new_port) = start_player("Example Kitchen Player").await;
    let service = SettingsService::open(Arc::new(InMemorySettings::default()), || {
        Settings::default().change(player_at(old_port)).unwrap()
    })
    .unwrap()
    .service;

    let supervised = supervise(
        service.subscribe(),
        watch::channel(None).1,
        None,
        Arc::new(SystemClock),
    );
    let monitor = PlayerMonitor::new(Vec::new());
    let mut published = monitor.handle().subscribe_published();
    tokio::spawn(monitor.run_with(supervised.devices, supervised.names));
    wait_for_name(&mut published, "Example Player").await;

    service.change(player_at(new_port)).unwrap();

    // Within 2 seconds, by the spec.
    tokio::time::timeout(
        Duration::from_secs(2),
        wait_for_name(&mut published, "Example Kitchen Player"),
    )
    .await
    .expect("the new player within 2 seconds");
    let asked = old.requests.load(Ordering::Relaxed);
    // Past the old monitor's next chance to ask: it waits at least 1 s
    // between polls.
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(
        old.requests.load(Ordering::Relaxed),
        asked,
        "the old player is no longer asked"
    );
}

#[tokio::test]
async fn other_changes_keep_the_device() {
    let service = SettingsService::open(Arc::new(InMemorySettings::default()), || {
        Settings::default().change(player_at(11000)).unwrap()
    })
    .unwrap()
    .service;
    let mut supervised = supervise(
        service.subscribe(),
        watch::channel(None).1,
        None,
        Arc::new(SystemClock),
    );
    supervised.devices.borrow_and_update();
    supervised.policies.borrow_and_update();

    service
        .change(SettingsChange {
            grace_minutes: Some(5),
            ..SettingsChange::default()
        })
        .unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;

    assert!(!supervised.devices.has_changed().unwrap(), "same device");
    assert!(supervised.policies.has_changed().unwrap());
    assert_eq!(supervised.policies.borrow().grace(), Duration::from_mins(5));
}

#[tokio::test]
async fn no_player_waits_for_setup() {
    let service = SettingsService::open(Arc::new(InMemorySettings::default()), Settings::default)
        .unwrap()
        .service;
    let supervised = supervise(
        service.subscribe(),
        watch::channel(None).1,
        None,
        Arc::new(SystemClock),
    );
    assert!(supervised.devices.borrow().is_none());
    assert!(supervised.policies.borrow().is_waiting_for_setup());
}
