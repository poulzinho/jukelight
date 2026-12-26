//! Spec: playback-monitoring, "Switching to another player" and "Running
//! without a player"; configuration, "Changes apply without a restart"
//! ("New speaker name").

#![allow(clippy::unwrap_used, clippy::expect_used)] // tests may panic on bad test data

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use jukelight_application::testing::{FakeDeviceMonitor, FakeProvider};
use jukelight_application::{DeviceMonitor, DeviceSlot, PlayerMonitor, SpeakerNames};
use jukelight_domain::{
    Content, DeviceSnapshot, Origin, PlaybackState, PlayerSnapshot, QueueView, Speaker,
    SpeakerKind, Track,
};
use tokio::sync::{mpsc, watch};

const WAIT: Duration = Duration::from_secs(1);

fn content(title: &str) -> Content {
    Content {
        track: Track {
            title: title.into(),
            artists: vec![],
            album: None,
        },
        artwork: None,
        position: None,
        quality: None,
        delivery: None,
        queue: QueueView::NotApplicable,
        service: None,
        palette: None,
        speakers: Vec::new(),
        held: false,
    }
}

fn device(name: &str, title: &str) -> DeviceSnapshot {
    DeviceSnapshot {
        maker: None,
        name: name.into(),
        player_key: format!("key-{name}"),
        online: true,
        state: PlaybackState::Playing,
        origin: Origin::Service {
            brand: None,
            id: "Qobuz".into(),
            name: "Qobuz".into(),
            cast: false,
        },
        content: Some(content(title)),
        outputs: Vec::new(),
    }
}

fn fake() -> (
    Arc<dyn DeviceMonitor>,
    mpsc::UnboundedSender<DeviceSnapshot>,
) {
    let (monitor, sender) = FakeDeviceMonitor::new();
    (Arc::new(monitor), sender)
}

/// Waits until the published snapshot matches `check`.
async fn published_until(
    published: &mut watch::Receiver<PlayerSnapshot>,
    check: impl Fn(&PlayerSnapshot) -> bool,
) -> PlayerSnapshot {
    tokio::time::timeout(WAIT, async {
        loop {
            {
                let snapshot = published.borrow_and_update();
                if check(&snapshot) {
                    return snapshot.clone();
                }
            }
            published.changed().await.unwrap();
        }
    })
    .await
    .unwrap_or_else(|_| {
        panic!(
            "the expected snapshot in time; last: {:?}",
            published.borrow()
        )
    })
}

struct Running {
    devices: watch::Sender<DeviceSlot>,
    names: watch::Sender<SpeakerNames>,
    published: watch::Receiver<PlayerSnapshot>,
    task: tokio::task::JoinHandle<()>,
}

fn start(monitor: PlayerMonitor, first: DeviceSlot) -> Running {
    let published = monitor.handle().subscribe_published();
    let (devices, device_slots) = watch::channel(first);
    let (names, name_changes) = watch::channel(SpeakerNames::default());
    let task = tokio::spawn(monitor.run_with(device_slots, name_changes));
    Running {
        devices,
        names,
        published,
        task,
    }
}

#[tokio::test]
async fn live_stream_across_the_switch() {
    let (old, old_reports) = fake();
    let mut running = start(PlayerMonitor::new(Vec::new()), Some(old));
    old_reports
        .send(device("Example Player", "Song A"))
        .unwrap();
    published_until(&mut running.published, |s| {
        s.player_name == "Example Player"
    })
    .await;

    let (new, new_reports) = fake();
    running.devices.send_replace(Some(new));
    new_reports
        .send(device("Example Kitchen Player", "Song B"))
        .unwrap();

    // The same receiver, never closed: the stream didn't drop.
    let snapshot = published_until(&mut running.published, |s| {
        s.player_name == "Example Kitchen Player"
    })
    .await;
    assert_eq!(snapshot.content.unwrap().track.title, "Song B");
    running.task.abort();
}

#[tokio::test]
async fn old_content_never_shows() {
    let (old, old_reports) = fake();
    let mut running = start(PlayerMonitor::new(Vec::new()), Some(old));
    old_reports
        .send(device("Example Player", "Song A"))
        .unwrap();
    published_until(&mut running.published, |s| s.content.is_some()).await;

    let (new, _new_reports) = fake();
    running.devices.send_replace(Some(new));

    let snapshot = published_until(&mut running.published, |s| !s.online).await;
    assert_eq!(snapshot.content, None);
    assert_eq!(snapshot.player_name, "");
    running.task.abort();
}

#[tokio::test]
async fn old_player_keeps_reporting() {
    let (old, old_reports) = fake();
    let mut running = start(PlayerMonitor::new(Vec::new()), Some(old));
    old_reports
        .send(device("Example Player", "Song A"))
        .unwrap();
    published_until(&mut running.published, |s| s.content.is_some()).await;

    let (new, _new_reports) = fake();
    running.devices.send_replace(Some(new));
    published_until(&mut running.published, |s| !s.online).await;

    // The old stream was dropped before the offline snapshot: a late report
    // from the old player can't even be sent.
    assert!(
        old_reports
            .send(device("Example Player", "Song C"))
            .is_err()
    );
    assert_eq!(running.published.borrow().content, None);
    running.task.abort();
}

/// On paused time, Tokio moves the clock only once every task is idle, so
/// when the hour has passed, the monitor has run and is waiting with no
/// player: the readiness the checks need.
#[tokio::test(start_paused = true)]
async fn no_player_yet() {
    let mut running = start(PlayerMonitor::new(Vec::new()), None);
    tokio::time::sleep(Duration::from_secs(3600)).await;

    let snapshot = running.published.borrow_and_update().clone();
    assert!(!snapshot.online);
    assert_eq!(snapshot.player_name, "");
    assert!(!running.task.is_finished(), "the monitor keeps running");
    running.task.abort();
}

#[tokio::test]
async fn player_set_later() {
    let mut running = start(PlayerMonitor::new(Vec::new()), None);

    let (player, reports) = fake();
    running.devices.send_replace(Some(player));
    reports.send(device("Example Player", "Song A")).unwrap();

    let snapshot = published_until(&mut running.published, |s| s.online).await;
    assert_eq!(snapshot.player_name, "Example Player");
    running.task.abort();
}

#[tokio::test]
async fn player_removed() {
    let (player, reports) = fake();
    let mut running = start(PlayerMonitor::new(Vec::new()), Some(player));
    reports.send(device("Example Player", "Song A")).unwrap();
    published_until(&mut running.published, |s| s.online).await;

    running.devices.send_replace(None);

    let snapshot = published_until(&mut running.published, |s| !s.online).await;
    assert_eq!(snapshot.player_name, "");
    running.task.abort();
}

#[tokio::test]
async fn new_speaker_name() {
    let provider = Arc::new(FakeProvider::claiming(
        "Music Assistant",
        Some(Content {
            speakers: vec![Speaker {
                name: "Example Portable Speaker".into(),
                kind: SpeakerKind::Speaker,
                playing: true,
                quality: None,
            }],
            ..content("Song A")
        }),
    ));
    let (player, reports) = fake();
    let mut running = start(PlayerMonitor::new(vec![provider]), Some(player));
    // A stream: the session the fake provider claims.
    reports
        .send(DeviceSnapshot {
            origin: Origin::Stream {
                url: "http://192.168.1.50:8097/stream".into(),
            },
            ..device("Example Player", "Song A")
        })
        .unwrap();
    published_until(&mut running.published, |s| s.content.is_some()).await;

    running.names.send_replace(SpeakerNames::new(
        HashMap::from([("Example Portable Speaker".into(), "Kitchen".into())]),
        None,
    ));

    let snapshot = published_until(&mut running.published, |s| {
        s.content
            .as_ref()
            .is_some_and(|c| c.speakers.first().is_some_and(|sp| sp.name == "Kitchen"))
    })
    .await;
    assert_eq!(snapshot.content.unwrap().speakers.len(), 1);
    running.task.abort();
}

/// Found in review (#64): every provider forgets the old player on a switch.
#[tokio::test]
async fn providers_are_reset_on_a_switch() {
    let provider = Arc::new(FakeProvider::not_claiming("Music Assistant"));
    let (old, old_reports) = fake();
    let mut running = start(PlayerMonitor::new(vec![provider.clone()]), Some(old));
    old_reports
        .send(device("Example Player", "Song A"))
        .unwrap();
    published_until(&mut running.published, |s| s.online).await;
    assert_eq!(provider.resets(), 0);

    running.devices.send_replace(None);
    published_until(&mut running.published, |s| !s.online).await;

    assert_eq!(provider.resets(), 1);
    running.task.abort();
}

/// Found in review (#64): `run_with` ends once both of its channels close.
#[tokio::test]
async fn both_channels_close() {
    let running = start(PlayerMonitor::new(Vec::new()), None);
    drop(running.devices);
    drop(running.names);
    tokio::time::timeout(WAIT, running.task)
        .await
        .expect("the monitor ends once both channels close")
        .unwrap();
}

/// Paused time again: once the clock moves, the monitor has seen the
/// closed channel and gone back to waiting.
#[tokio::test(start_paused = true)]
async fn one_channel_closing_keeps_it_running() {
    let running = start(PlayerMonitor::new(Vec::new()), None);
    drop(running.names);
    tokio::time::sleep(Duration::from_secs(3600)).await;
    assert!(!running.task.is_finished());
    running.task.abort();
}
