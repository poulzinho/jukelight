//! Spec: session-music-assistant, "Following the stored connection": the
//! monitor follows a provider slot, so the Music Assistant provider can be
//! added, replaced and removed while Jukelight runs.

#![allow(clippy::unwrap_used, clippy::expect_used)] // tests may panic on bad test data

use std::sync::Arc;
use std::time::Duration;

use jukelight_application::testing::{FakeDeviceMonitor, FakeProvider};
use jukelight_application::{
    DeviceMonitor, PlayerMonitor, ProviderSlot, SessionProvider, SpeakerNames,
};
use jukelight_domain::{
    Content, DeviceSnapshot, Origin, PlaybackState, PlayerSnapshot, QueueView, Track,
};
use tokio::sync::{mpsc, watch};

const WAIT: Duration = Duration::from_secs(2);

fn stream_device() -> DeviceSnapshot {
    DeviceSnapshot {
        maker: None,
        name: "Example Player".into(),
        player_key: "aabbccddeeff".into(),
        online: true,
        state: PlaybackState::Playing,
        origin: Origin::Stream {
            url: "http://192.168.1.50:8097/flow/aabbccddeeff/1.flac".into(),
        },
        content: None,
        outputs: Vec::new(),
    }
}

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

struct Running {
    reports: mpsc::UnboundedSender<DeviceSnapshot>,
    slot: watch::Sender<ProviderSlot>,
    published: watch::Receiver<PlayerSnapshot>,
    _devices: watch::Sender<Option<Arc<dyn DeviceMonitor>>>,
    _names: watch::Sender<SpeakerNames>,
}

fn start(first: ProviderSlot) -> Running {
    let (device, reports) = FakeDeviceMonitor::new();
    let (slot, slots) = watch::channel(first);
    let monitor = PlayerMonitor::new(Vec::new()).with_provider_slot(slots);
    let published = monitor.handle().subscribe_published();
    let (devices, device_slots) = watch::channel(Some(Arc::new(device) as Arc<dyn DeviceMonitor>));
    let (names, name_changes) = watch::channel(SpeakerNames::default());
    tokio::spawn(monitor.run_with(device_slots, name_changes));
    Running {
        reports,
        slot,
        published,
        _devices: devices,
        _names: names,
    }
}

async fn published_until(
    published: &mut watch::Receiver<PlayerSnapshot>,
    what: &str,
    done: impl Fn(&PlayerSnapshot) -> bool,
) -> PlayerSnapshot {
    tokio::time::timeout(WAIT, published.wait_for(|snapshot| done(snapshot)))
        .await
        .unwrap_or_else(|_| panic!("never published: {what}"))
        .unwrap()
        .clone()
}

fn title(snapshot: &PlayerSnapshot) -> Option<&str> {
    snapshot
        .content
        .as_ref()
        .map(|content| content.track.title.as_str())
}

fn provider(title: &str) -> Arc<FakeProvider> {
    Arc::new(FakeProvider::claiming(
        "Music Assistant",
        Some(content(title)),
    ))
}

#[tokio::test]
async fn a_provider_added_later_is_followed() {
    let mut running = start(None);
    running.reports.send(stream_device()).unwrap();
    let snapshot = published_until(&mut running.published, "the plain stream", |s| {
        s.player_name == "Example Player"
    })
    .await;
    assert_ne!(snapshot.session.label, "Music Assistant");

    let added = provider("Song A");
    running
        .slot
        .send_replace(Some(Arc::clone(&added) as Arc<dyn SessionProvider>));

    published_until(
        &mut running.published,
        "the added provider's content",
        |s| title(s) == Some("Song A"),
    )
    .await;
    assert_eq!(
        added.followed().last().map(|d| d.player_key.as_str()),
        Some("aabbccddeeff"),
        "the new provider is told about the device at once"
    );
}

#[tokio::test]
async fn a_replaced_provider_never_shows_again() {
    let old = provider("Song A");
    let mut running = start(Some(Arc::clone(&old) as Arc<dyn SessionProvider>));
    running.reports.send(stream_device()).unwrap();
    published_until(&mut running.published, "the old provider", |s| {
        title(s) == Some("Song A")
    })
    .await;

    let new = provider("Song B");
    running
        .slot
        .send_replace(Some(Arc::clone(&new) as Arc<dyn SessionProvider>));
    published_until(&mut running.published, "the new provider", |s| {
        title(s) == Some("Song B")
    })
    .await;

    // The old provider's updates are no longer listened to or shown.
    old.set_content(Some(content("Song A again")));
    running.reports.send(stream_device()).unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(title(&running.published.borrow()), Some("Song B"));
}

#[tokio::test]
async fn a_removed_provider_leaves_the_plain_stream() {
    let old = provider("Song A");
    let mut running = start(Some(Arc::clone(&old) as Arc<dyn SessionProvider>));
    running.reports.send(stream_device()).unwrap();
    published_until(&mut running.published, "the provider", |s| {
        title(s) == Some("Song A")
    })
    .await;

    running.slot.send_replace(None);

    let snapshot = published_until(&mut running.published, "the plain stream", |s| {
        title(s) != Some("Song A")
    })
    .await;
    assert_ne!(snapshot.session.label, "Music Assistant");
}

/// A provider whose content changes right after the monitor first reads
/// it: the change falls between the rebuild and anything that listens
/// later.
struct ChangesWhenFirstRead {
    content: std::sync::Mutex<Content>,
    read: std::sync::atomic::AtomicBool,
    updates: watch::Sender<()>,
}

impl SessionProvider for ChangesWhenFirstRead {
    fn label(&self) -> &'static str {
        "Music Assistant"
    }

    fn claims(&self, device: &DeviceSnapshot) -> bool {
        matches!(device.origin, Origin::Stream { .. })
    }

    fn content(&self) -> Option<Content> {
        let mut content = self.content.lock().unwrap();
        let now = content.clone();
        if !self.read.swap(true, std::sync::atomic::Ordering::SeqCst) {
            *content = self::content("Song B");
            self.updates.send_replace(());
        }
        Some(now)
    }

    fn follow(&self, _device: &DeviceSnapshot) {}

    fn updates(&self) -> futures::stream::BoxStream<'static, ()> {
        jukelight_application::testing::ticks(&self.updates)
    }
}

/// Found in review (#70): the monitor listens to a new provider before it
/// rebuilds, so a change right after the rebuild still shows.
#[tokio::test]
async fn content_changed_while_the_slot_changes_still_shows() {
    let mut running = start(None);
    running.reports.send(stream_device()).unwrap();
    published_until(&mut running.published, "the plain stream", |s| {
        s.player_name == "Example Player"
    })
    .await;

    running
        .slot
        .send_replace(Some(Arc::new(ChangesWhenFirstRead {
            content: std::sync::Mutex::new(content("Song A")),
            read: std::sync::atomic::AtomicBool::new(false),
            updates: watch::channel(()).0,
        }) as Arc<dyn SessionProvider>));

    published_until(
        &mut running.published,
        "the content after the change",
        |s| title(s) == Some("Song B"),
    )
    .await;
}
