//! Jukelight's composition root: configuration, wiring and lifecycle.

mod admin;
pub mod config;
mod secret_key;
pub mod settings;
mod supervisor;

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use jukelight_adapter_artwork::{ArtworkProxy, LogoFolder};
use jukelight_adapter_bluos::{BluosProbe, MdnsDiscovery};
use jukelight_adapter_fake::FakeDevice;
use jukelight_adapter_http::{AdminApi, HttpConfig, admin_router, router_with_shutdown};
use jukelight_adapter_music_assistant::{MdnsServerDiscovery, MusicAssistantClient};
use jukelight_adapter_shelly::ShellyProbe;
use jukelight_application::{
    AdminService, AgentTokens, Clock, DeviceMonitor, DisplayController, MusicAssistantConnection,
    PlayerMonitor, PlugSettings, SecretStore, SessionProvider, SystemClock,
};

pub use crate::admin::{admin_addresses, local_admin_addresses, reset_admin};
use crate::config::Config;
pub use crate::supervisor::{Supervised, supervise};

#[derive(Debug, thiserror::Error)]
pub enum RunError {
    #[error(transparent)]
    Scenario(#[from] jukelight_adapter_fake::UnknownScenario),
    #[error(transparent)]
    Settings(#[from] settings::SettingsError),
    #[error("cannot read the Music Assistant connection: {0}")]
    MusicAssistant(#[from] jukelight_application::StorageError),
    #[error("cannot serve HTTP: {0}")]
    Io(#[from] std::io::Error),
}

/// Runs Jukelight until the process receives Ctrl-C or SIGTERM.
pub async fn run(config: Config) -> Result<(), RunError> {
    let clock: Arc<dyn Clock> = Arc::new(SystemClock);
    let settings = settings::open(&config)?;
    for message in &settings.messages {
        message.log();
    }

    // The fake device's controls must live as long as the device.
    let (fake, _fake_controls): (Option<Arc<dyn DeviceMonitor>>, _) = match &config.fake_device {
        Some(scenario) => {
            tracing::info!(scenario, "using the fake device");
            let (device, controls) = FakeDevice::new(scenario, Arc::clone(&clock))?;
            (Some(Arc::new(device)), Some(controls))
        }
        None => (None, None),
    };

    let mut providers: Vec<Arc<dyn SessionProvider>> = Vec::new();
    if let Some(scenario) = &config.fake_device
        && let Some(provider) = jukelight_adapter_fake::music_assistant(scenario, clock.as_ref())
    {
        providers.push(provider);
    }
    let settings_service = Arc::new(settings.service);
    let admin = Arc::new(AdminService::new(
        Arc::clone(&settings.database) as _,
        settings_service.subscribe(),
        fake.is_some(),
        Arc::clone(&clock),
    ));
    let music_assistant = Arc::new(MusicAssistantConnection::new(
        Arc::clone(&settings_service),
        Arc::clone(&settings.secrets) as Arc<dyn SecretStore>,
        Arc::clone(&settings.secrets) as _,
    )?);
    let plug = Arc::new(PlugSettings::new(
        Arc::clone(&settings_service),
        Arc::clone(&settings.secrets) as Arc<dyn SecretStore>,
        settings.secrets as _,
    ));
    let agent_tokens = Arc::new(AgentTokens::new(settings.database, Arc::clone(&clock)));
    let supervised = supervise(
        settings_service.subscribe(),
        music_assistant.subscribe(),
        fake,
        Arc::clone(&clock),
    );
    let monitor = PlayerMonitor::new(providers).with_provider_slot(supervised.providers);
    let player = monitor.handle();
    let display = DisplayController::new(*supervised.policies.borrow(), Arc::clone(&clock));
    let display_handle = display.handle();
    tokio::spawn(display.run_with(player.subscribe_published(), supervised.policies));
    tokio::spawn(monitor.run_with(supervised.devices, supervised.names));

    let (stop, shutdown) = tokio::sync::watch::channel(false);
    let app = router_with_shutdown(
        player,
        display_handle,
        Arc::new(ArtworkProxy::new()),
        // Logos added or replaced in the folder show within a few seconds.
        Arc::new(LogoFolder::new(
            &config.brand_assets,
            Duration::from_secs(5),
        )),
        &HttpConfig::default(),
        shutdown,
    )
    .merge(admin_router(AdminApi {
        admin,
        settings: settings_service,
        discovery: Arc::new(MdnsDiscovery),
        probe: Arc::new(BluosProbe::new()),
        addresses: local_admin_addresses(config.http_port),
        discovery_wait: Duration::from_secs(5),
        music_assistant,
        music_assistant_login: Arc::new(MusicAssistantClient::new()),
        music_assistant_probe: Arc::new(MusicAssistantClient::new()),
        music_assistant_discovery: Arc::new(MdnsServerDiscovery),
        plug,
        agent_tokens,
        plug_probe: Arc::new(ShellyProbe::new()),
    }));
    let listener = tokio::net::TcpListener::bind(("0.0.0.0", config.http_port)).await?;
    tracing::info!(port = config.http_port, "serving the kiosk and API");
    // With the peer's address: the setup code goes only to this machine.
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        shutdown_signal().await;
        tracing::info!("stopping");
        // End the kiosks' live streams; they reconnect to the next start.
        let _ = stop.send(true);
    })
    .await?;
    tracing::info!("stopped");
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
}
