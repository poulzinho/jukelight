//! Spec: configuration, "Stored settings" (the smart plug), administration,
//! "Admin API" ("Store the plug", "Change the plug's address only"), and the
//! plug settings the display agent gets.

#![allow(clippy::unwrap_used, clippy::expect_used)] // tests may panic on bad test data

use std::sync::Arc;

use jukelight_application::testing::{
    InMemorySecrets, InMemorySettings, InMemorySettingsWithSecret,
};
use jukelight_application::{
    AgentPlug, ChangeError, PlugSettings, PlugStatus, Secret, SecretName, SecretStore, SecretValue,
    SettingsService, TokenState,
};
use jukelight_domain::{Plug, PlugAddress, PlugKind, Settings};

struct World {
    settings: Arc<SettingsService>,
    secrets: Arc<InMemorySecrets>,
    plug: PlugSettings,
}

fn world() -> World {
    let repository = Arc::new(InMemorySettings::default());
    let settings = Arc::new(
        SettingsService::open(Arc::clone(&repository) as _, Settings::default)
            .unwrap()
            .service,
    );
    let secrets = Arc::new(InMemorySecrets::default());
    let plug = PlugSettings::new(
        Arc::clone(&settings),
        Arc::clone(&secrets) as Arc<dyn SecretStore>,
        Arc::new(InMemorySettingsWithSecret::new(
            repository,
            Arc::clone(&secrets),
        )),
    );
    World {
        settings,
        secrets,
        plug,
    }
}

fn shelly(host: &str) -> Plug {
    Plug {
        kind: PlugKind::ShellyGen2,
        address: PlugAddress::new(host).unwrap(),
    }
}

#[test]
fn no_plug_at_first() {
    let world = world();
    assert_eq!(
        world.plug.status().unwrap(),
        PlugStatus {
            plug: None,
            password: TokenState::NotSet
        }
    );
    assert_eq!(world.plug.for_agent().unwrap(), None);
}

#[test]
fn store_the_plug_with_a_password() {
    let world = world();
    let status = world
        .plug
        .store(
            PlugKind::ShellyGen2,
            "192.168.1.60",
            Some(Secret::new("example-plug-password")),
        )
        .unwrap();
    assert_eq!(
        status,
        PlugStatus {
            plug: Some(shelly("192.168.1.60")),
            password: TokenState::Set
        }
    );
    assert_eq!(
        world.settings.current().plug(),
        Some(&shelly("192.168.1.60"))
    );
    assert_eq!(
        world.plug.for_agent().unwrap(),
        Some(AgentPlug {
            plug: shelly("192.168.1.60"),
            password: Some(Secret::new("example-plug-password")),
        })
    );
}

#[test]
fn change_the_address_only_and_the_password_stays() {
    let world = world();
    world
        .plug
        .store(
            PlugKind::ShellyGen2,
            "192.168.1.60",
            Some(Secret::new("example-plug-password")),
        )
        .unwrap();
    let status = world
        .plug
        .store(PlugKind::ShellyGen2, "192.168.1.61", None)
        .unwrap();
    assert_eq!(status.plug, Some(shelly("192.168.1.61")));
    assert_eq!(status.password, TokenState::Set);
    assert_eq!(
        world.secrets.get(SecretName::PlugPassword).unwrap(),
        SecretValue::Set(Secret::new("example-plug-password"))
    );
}

#[test]
fn an_invalid_address_stores_nothing() {
    let world = world();
    let error = world
        .plug
        .store(
            PlugKind::ShellyGen2,
            "192.168.1.60:80",
            Some(Secret::new("example-plug-password")),
        )
        .unwrap_err();
    assert!(matches!(error, ChangeError::Refused(_)), "{error:?}");
    assert_eq!(world.plug.status().unwrap().plug, None);
    assert_eq!(
        world.secrets.get(SecretName::PlugPassword).unwrap(),
        SecretValue::NotSet
    );
}

#[test]
fn remove_the_plug_and_its_password() {
    let world = world();
    world
        .plug
        .store(
            PlugKind::ShellyGen2,
            "192.168.1.60",
            Some(Secret::new("example-plug-password")),
        )
        .unwrap();
    let status = world.plug.remove().unwrap();
    assert_eq!(
        status,
        PlugStatus {
            plug: None,
            password: TokenState::NotSet
        }
    );
    assert_eq!(world.plug.for_agent().unwrap(), None);
}

#[test]
fn an_unreadable_password_is_reported_and_the_agent_gets_none() {
    let world = world();
    world
        .plug
        .store(
            PlugKind::ShellyGen2,
            "192.168.1.60",
            Some(Secret::new("example-plug-password")),
        )
        .unwrap();
    world.secrets.make_unreadable(SecretName::PlugPassword);
    assert_eq!(
        world.plug.status().unwrap().password,
        TokenState::Unreadable
    );
    assert_eq!(
        world.plug.for_agent().unwrap(),
        Some(AgentPlug {
            plug: shelly("192.168.1.60"),
            password: None,
        })
    );
}

#[test]
fn the_password_has_its_own_name_and_is_never_printed() {
    assert_eq!(SecretName::PlugPassword.key(), "plug/password");
    assert_eq!(SecretName::PlugPassword.label(), "plug password");
    let agent = AgentPlug {
        plug: shelly("192.168.1.60"),
        password: Some(Secret::new("example-plug-password")),
    };
    assert!(!format!("{agent:?}").contains("example-plug-password"));
}
