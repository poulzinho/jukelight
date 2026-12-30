//! Turns the stored settings into what the running services follow: the
//! device to watch, the Music Assistant provider, your speaker names and the
//! display policy. A new player address builds a new device monitor, and a
//! new Music Assistant address or token a new provider; other changes keep
//! both.

use std::collections::HashMap;
use std::sync::Arc;

use jukelight_adapter_bluos::{BluosConfig, BluosMonitor};
use jukelight_adapter_music_assistant::{MusicAssistantConfig, MusicAssistantProvider, Token};
use jukelight_application::{
    Clock, DeviceMonitor, DeviceSlot, ProviderSlot, Secret, SessionProvider, SpeakerNames,
};
use jukelight_domain::{DisplayPolicy, MusicAssistantAddress, PlayerAddress, Settings};
use tokio::sync::watch;

/// What the monitor and the display controller follow.
pub struct Supervised {
    pub devices: watch::Receiver<DeviceSlot>,
    pub providers: watch::Receiver<ProviderSlot>,
    pub names: watch::Receiver<SpeakerNames>,
    pub policies: watch::Receiver<DisplayPolicy>,
}

/// Follows `settings` and the Music Assistant `token` until the settings'
/// sender is dropped. With a `fake` device, that device is followed whatever
/// player is stored, and counts as a set player. Must be called inside a
/// Tokio runtime.
pub fn supervise(
    mut settings: watch::Receiver<Settings>,
    mut token: watch::Receiver<Option<Secret>>,
    fake: Option<Arc<dyn DeviceMonitor>>,
    clock: Arc<dyn Clock>,
) -> Supervised {
    let first = settings.borrow_and_update().clone();
    let mut address = first.player().cloned();
    let mut connection = (
        first.music_assistant().cloned(),
        token.borrow_and_update().clone(),
    );
    let (providers, provider_slots) = watch::channel(provider_for(&connection, &clock));
    let (devices, device_slots) = watch::channel(match &fake {
        Some(fake) => Some(Arc::clone(fake)),
        None => device_for(address.as_ref(), &clock),
    });
    let (names, name_changes) = watch::channel(names_of(&first));
    let (policies, policy_changes) = watch::channel(policy_of(&first, fake.is_some()));

    tokio::spawn(async move {
        let mut token_open = true;
        loop {
            tokio::select! {
                changed = settings.changed() => if changed.is_err() {
                    return;
                },
                changed = token.changed(), if token_open => {
                    if changed.is_ok() {
                        tracing::info!("the Music Assistant token changed");
                    } else {
                        token_open = false;
                    }
                },
            }
            let next = settings.borrow_and_update().clone();
            let next_connection = (
                next.music_assistant().cloned(),
                token.borrow_and_update().clone(),
            );
            if next_connection != connection {
                connection = next_connection;
                // Dropping the old provider ends its polling.
                providers.send_replace(provider_for(&connection, &clock));
            }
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
        providers: provider_slots,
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

/// A provider for a stored address with a readable token, else none.
fn provider_for(
    (address, token): &(Option<MusicAssistantAddress>, Option<Secret>),
    clock: &Arc<dyn Clock>,
) -> ProviderSlot {
    let (Some(address), Some(token)) = (address, token) else {
        tracing::info!("not following Music Assistant");
        return None;
    };
    tracing::info!("following Music Assistant sessions");
    let config = MusicAssistantConfig {
        url: address.clone(),
        token: Token::new(token.expose()),
    };
    let provider = MusicAssistantProvider::new(&config, Arc::clone(clock));
    tokio::spawn(provider.run());
    Some(Arc::new(provider) as Arc<dyn SessionProvider>)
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
