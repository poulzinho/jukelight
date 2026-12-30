//! Turns the stored settings into what the running services follow: the
//! device to watch, your speaker names and the display policy. A new player
//! address builds a new device monitor; other changes keep the device.

use std::collections::HashMap;
use std::sync::Arc;

use jukelight_adapter_bluos::{BluosConfig, BluosMonitor};
use jukelight_application::{Clock, DeviceMonitor, DeviceSlot, SpeakerNames};
use jukelight_domain::{DisplayPolicy, PlayerAddress, Settings};
use tokio::sync::watch;

/// What the monitor and the display controller follow.
pub struct Supervised {
    pub devices: watch::Receiver<DeviceSlot>,
    pub names: watch::Receiver<SpeakerNames>,
    pub policies: watch::Receiver<DisplayPolicy>,
}

/// Follows `settings` until its sender is dropped. With a `fake` device,
/// that device is followed whatever player is stored, and counts as a set
/// player. Must be called inside a Tokio runtime.
pub fn supervise(
    mut settings: watch::Receiver<Settings>,
    fake: Option<Arc<dyn DeviceMonitor>>,
    clock: Arc<dyn Clock>,
) -> Supervised {
    let first = settings.borrow_and_update().clone();
    let mut address = first.player().cloned();
    let (devices, device_slots) = watch::channel(match &fake {
        Some(fake) => Some(Arc::clone(fake)),
        None => device_for(address.as_ref(), &clock),
    });
    let (names, name_changes) = watch::channel(names_of(&first));
    let (policies, policy_changes) = watch::channel(policy_of(&first, fake.is_some()));

    tokio::spawn(async move {
        while settings.changed().await.is_ok() {
            let next = settings.borrow_and_update().clone();
            if fake.is_none() && next.player() != address.as_ref() {
                address = next.player().cloned();
                if let Some(player) = &address {
                    tracing::info!(port = player.port(), "following a new player");
                } else {
                    tracing::info!("no player set; waiting for setup");
                }
                devices.send_replace(device_for(address.as_ref(), &clock));
            }
            names.send_if_modified(|current| replace_if_changed(current, names_of(&next)));
            policies.send_if_modified(|current| {
                replace_if_changed(current, policy_of(&next, fake.is_some()))
            });
        }
    });

    Supervised {
        devices: device_slots,
        names: name_changes,
        policies: policy_changes,
    }
}

fn device_for(address: Option<&PlayerAddress>, clock: &Arc<dyn Clock>) -> DeviceSlot {
    address.map(|player| {
        let config = BluosConfig {
            host: player.host().to_owned(),
            port: player.port(),
        };
        Arc::new(BluosMonitor::new(&config, Arc::clone(clock))) as Arc<dyn DeviceMonitor>
    })
}

fn names_of(settings: &Settings) -> SpeakerNames {
    SpeakerNames::new(
        settings
            .speaker_names()
            .iter()
            .map(|(reported, name)| (reported.clone(), name.clone()))
            .collect::<HashMap<_, _>>(),
        settings.output_speaker().map(str::to_owned),
    )
}

fn policy_of(settings: &Settings, fake: bool) -> DisplayPolicy {
    DisplayPolicy::new(settings.grace())
        .with_input_limit(settings.input_limit())
        .waiting_for_setup(settings.player().is_none() && !fake)
}

fn replace_if_changed<T: PartialEq>(current: &mut T, next: T) -> bool {
    let changed = *current != next;
    *current = next;
    changed
}
