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
    Clock, Connection, DeviceMonitor, DeviceSlot, ProviderSlot, SessionProvider, SpeakerNames,
};
use jukelight_domain::{DisplayPolicy, PlayerAddress, Settings};
use tokio::sync::watch;
use tokio::task::AbortHandle;

/// What the monitor and the display controller follow.
pub struct Supervised {
    pub devices: watch::Receiver<DeviceSlot>,
    pub providers: watch::Receiver<ProviderSlot>,
    pub names: watch::Receiver<SpeakerNames>,
    pub policies: watch::Receiver<DisplayPolicy>,
}

/// Follows `settings` and the Music Assistant `connections` until the
/// settings' sender is dropped. With a `fake` device, that device is followed whatever
/// player is stored, and counts as a set player. Must be called inside a
/// Tokio runtime.
pub fn supervise(
    mut settings: watch::Receiver<Settings>,
    mut connections: watch::Receiver<Option<Connection>>,
    fake: Option<Arc<dyn DeviceMonitor>>,
    clock: Arc<dyn Clock>,
) -> Supervised {
    let first = settings.borrow_and_update().clone();
    let mut address = first.player().cloned();
    let mut connection = connections.borrow_and_update().clone();
    let (first_provider, mut polling) = provider_for(connection.as_ref(), &clock);
    let (providers, provider_slots) = watch::channel(first_provider);
    let (devices, device_slots) = watch::channel(match &fake {
        Some(fake) => Some(Arc::clone(fake)),
        None => device_for(address.as_ref(), &clock),
    });
    let (names, name_changes) = watch::channel(names_of(&first));
    let (policies, policy_changes) = watch::channel(policy_of(&first, fake.is_some()));

    tokio::spawn(async move {
        let mut connections_open = true;
        loop {
            tokio::select! {
                changed = settings.changed() => if changed.is_err() {
                    return;
                },
                changed = connections.changed(), if connections_open => {
                    connections_open = changed.is_ok();
                },
            }
            let next = settings.borrow_and_update().clone();
            let next_connection = connections.borrow_and_update().clone();
            if next_connection != connection {
                let token = |c: &Option<Connection>| c.as_ref().map(|c| c.token.clone());
                if token(&next_connection) != token(&connection) {
                    tracing::info!("the Music Assistant token changed");
                }
                connection = next_connection;
                // Stop the old provider's poll now, even one waiting for an
                // answer, then hand over the new provider.
                if let Some(old) = polling.take() {
                    old.abort();
                }
                let (provider, next_polling) = provider_for(connection.as_ref(), &clock);
                polling = next_polling;
                providers.send_replace(provider);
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

/// A provider for a usable connection, else none, and the handle that
/// stops its polling.
fn provider_for(
    connection: Option<&Connection>,
    clock: &Arc<dyn Clock>,
) -> (ProviderSlot, Option<AbortHandle>) {
    let Some(connection) = connection else {
        tracing::info!("not following Music Assistant");
        return (None, None);
    };
    tracing::info!("following Music Assistant sessions");
    let config = MusicAssistantConfig {
        url: connection.address.clone(),
        token: Token::new(connection.token.expose()),
    };
    let provider = MusicAssistantProvider::new(&config, Arc::clone(clock));
    let polling = tokio::spawn(provider.run()).abort_handle();
    (
        Some(Arc::new(provider) as Arc<dyn SessionProvider>),
        Some(polling),
    )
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
