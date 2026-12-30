use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use futures::stream::BoxStream;
use futures::{StreamExt, stream};
use jukelight_domain::{DeviceSnapshot, PlayerEvent, PlayerSnapshot, detect_changes};
use tokio::sync::{broadcast, watch};
use tokio::time::Instant;

use crate::names::SpeakerNames;
use crate::{DeviceMonitor, SessionProvider, arbitrate};

const EVENT_CAPACITY: usize = 64;

/// The longest a new session waits for a settling provider.
const SETTLE: Duration = Duration::from_secs(2);

/// Follows a device and keeps the player snapshot up to date.
///
/// Two snapshot channels exist: `current` changes with every report (it has
/// the freshest position), `published` only when something changed beyond
/// normal progress, which is what live clients need.
pub struct PlayerMonitor {
    providers: Vec<Arc<dyn SessionProvider>>,
    names: Mutex<SpeakerNames>,
    /// The last device report, to rebuild from when a provider updates.
    last_device: Mutex<Option<DeviceSnapshot>>,
    current: watch::Sender<PlayerSnapshot>,
    published: watch::Sender<PlayerSnapshot>,
    events: broadcast::Sender<PlayerEvent>,
    /// When a provider started settling the device's origin, while it is.
    settling_since: Mutex<Option<Instant>>,
    /// When to rebuild anyway, while a provider is still settling.
    deadline: watch::Sender<Option<Instant>>,
    /// A change was held back from `published` while a provider settled.
    held_back: AtomicBool,
}

/// The device to follow, or none while no player is set. Each new value
/// replaces the device followed before.
pub type DeviceSlot = Option<Arc<dyn DeviceMonitor>>;

/// Read access to a running monitor, for the HTTP layer and other consumers.
#[derive(Clone)]
pub struct PlayerHandle {
    current: watch::Receiver<PlayerSnapshot>,
    published: watch::Receiver<PlayerSnapshot>,
    events: broadcast::Sender<PlayerEvent>,
}

impl PlayerMonitor {
    pub fn new(providers: Vec<Arc<dyn SessionProvider>>) -> Self {
        Self::with_names(providers, SpeakerNames::default())
    }

    /// With your names for speakers and the player's output speaker.
    pub fn with_names(providers: Vec<Arc<dyn SessionProvider>>, names: SpeakerNames) -> Self {
        let initial = PlayerSnapshot::nothing_playing("");
        let (current, _) = watch::channel(initial.clone());
        let (published, _) = watch::channel(initial);
        let (events, _) = broadcast::channel(EVENT_CAPACITY);
        Self {
            providers,
            names: Mutex::new(names),
            last_device: Mutex::new(None),
            current,
            published,
            events,
            settling_since: Mutex::new(None),
            deadline: watch::channel(None).0,
            held_back: AtomicBool::new(false),
        }
    }

    pub fn handle(&self) -> PlayerHandle {
        PlayerHandle {
            current: self.current.subscribe(),
            published: self.published.subscribe(),
            events: self.events.clone(),
        }
    }

    /// Processes one device snapshot: providers are told about it first, then
    /// the player snapshot is rebuilt.
    pub fn apply(&self, device: &DeviceSnapshot) {
        for provider in &self.providers {
            provider.follow(device);
        }
        *self
            .last_device
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(device.clone());
        self.rebuild(device);
    }

    /// Rebuilds the player snapshot from the last device report, after a
    /// provider published new content.
    pub fn refresh(&self) {
        let device = self
            .last_device
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(device) = device {
            self.rebuild(&device);
        }
    }

    fn rebuild(&self, device: &DeviceSnapshot) {
        let settling = self.waits_for_settling(device);
        let next = self
            .names
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .apply(arbitrate(device, &self.providers));
        self.publish(next, settling);
    }

    /// Publishes `next` as the current snapshot, and to live clients unless
    /// a provider is settling.
    fn publish(&self, next: PlayerSnapshot, settling: bool) {
        let changes = detect_changes(&self.current.borrow(), &next);

        // While a provider settles, live clients keep what they had; the
        // current snapshot and the events follow the device as usual.
        if settling {
            if changes.material {
                self.held_back.store(true, Ordering::Relaxed);
            }
        } else if changes.material || self.held_back.swap(false, Ordering::Relaxed) {
            self.published.send_replace(next.clone());
        }
        self.current.send_replace(next);
        for event in changes.events {
            // No receivers is fine: events are for whoever listens.
            let _ = self.events.send(event);
        }
    }

    /// Whether the snapshot waits for a provider still settling the device's
    /// origin: for at most `SETTLE`, after which it is rebuilt anyway.
    fn waits_for_settling(&self, device: &DeviceSnapshot) -> bool {
        let settling = self
            .providers
            .iter()
            .any(|provider| provider.settling(device));
        let mut since = self
            .settling_since
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if !settling {
            *since = None;
            self.deadline
                .send_if_modified(|deadline| deadline.take().is_some());
            return false;
        }
        let started = *since.get_or_insert_with(Instant::now);
        let deadline = started + SETTLE;
        if Instant::now() >= deadline {
            self.deadline
                .send_if_modified(|current| current.take().is_some());
            return false;
        }
        self.deadline.send_if_modified(|current| {
            let changed = *current != Some(deadline);
            *current = Some(deadline);
            changed
        });
        true
    }

    /// Follows one device and the providers until the device stream ends.
    pub async fn run(self, device: Arc<dyn DeviceMonitor>) {
        let (_devices, slots) = watch::channel(Some(device));
        let (_names, names) = watch::channel(self.current_names());
        self.follow(slots, names, true).await;
    }

    /// Follows the device in `devices` and the providers, switching device
    /// and speaker names as they change, until both channels close.
    pub async fn run_with(
        self,
        devices: watch::Receiver<DeviceSlot>,
        names: watch::Receiver<SpeakerNames>,
    ) {
        self.follow(devices, names, false).await;
    }

    async fn follow(
        self,
        mut devices: watch::Receiver<DeviceSlot>,
        mut names: watch::Receiver<SpeakerNames>,
        end_with_the_device: bool,
    ) {
        let mut snapshots = Self::snapshots_of(devices.borrow_and_update().as_ref());
        *self.names.lock().unwrap_or_else(PoisonError::into_inner) =
            names.borrow_and_update().clone();
        let mut names_open = true;
        let mut devices_open = true;
        let mut updates = stream::select_all(self.providers.iter().map(|p| p.updates()));
        let mut deadline = self.deadline.subscribe();
        loop {
            let wake = *deadline.borrow_and_update();
            tokio::select! {
                snapshot = snapshots.next() => match snapshot {
                    Some(snapshot) => self.apply(&snapshot),
                    None if end_with_the_device => return,
                    // The device's stream ended: wait for the next device.
                    None => snapshots = stream::pending().boxed(),
                },
                changed = devices.changed(), if devices_open => {
                    if changed.is_ok() {
                        // Dropping the old stream ends its connection, so
                        // the old player's reports can't arrive any more.
                        snapshots = Self::snapshots_of(devices.borrow_and_update().as_ref());
                        self.forget_device();
                    } else {
                        devices_open = false;
                        if !names_open && !end_with_the_device {
                            return;
                        }
                    }
                },
                changed = names.changed(), if names_open => {
                    if changed.is_ok() {
                        *self.names.lock().unwrap_or_else(PoisonError::into_inner) =
                            names.borrow_and_update().clone();
                        self.refresh();
                    } else {
                        names_open = false;
                        if !devices_open && !end_with_the_device {
                            return;
                        }
                    }
                },
                Some(()) = updates.next() => self.refresh(),
                // A settling provider ran out of time: show what is known.
                () = async {
                    match wake {
                        Some(at) => tokio::time::sleep_until(at).await,
                        None => std::future::pending().await,
                    }
                } => self.refresh(),
                _ = deadline.changed() => {}
            }
        }
    }
}

impl PlayerMonitor {
    fn snapshots_of(device: Option<&Arc<dyn DeviceMonitor>>) -> BoxStream<'static, DeviceSnapshot> {
        match device {
            Some(device) => device.snapshots(),
            None => stream::pending().boxed(),
        }
    }

    fn current_names(&self) -> SpeakerNames {
        self.names
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// After a switch: nothing known about the new player yet, and nothing
    /// of the old one may show.
    fn forget_device(&self) {
        for provider in &self.providers {
            provider.reset();
        }
        *self
            .last_device
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = None;
        *self
            .settling_since
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = None;
        self.deadline
            .send_if_modified(|deadline| deadline.take().is_some());
        self.held_back.store(false, Ordering::Relaxed);
        self.publish(PlayerSnapshot::nothing_playing(""), false);
    }
}

impl PlayerHandle {
    /// The latest snapshot, with the freshest position.
    pub fn current(&self) -> PlayerSnapshot {
        self.current.borrow().clone()
    }

    /// Snapshots that changed beyond normal progress.
    pub fn subscribe_published(&self) -> watch::Receiver<PlayerSnapshot> {
        self.published.clone()
    }

    pub fn subscribe_events(&self) -> broadcast::Receiver<PlayerEvent> {
        self.events.subscribe()
    }
}
