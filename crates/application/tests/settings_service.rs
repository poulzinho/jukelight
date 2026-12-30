//! Spec: configuration, "Stored settings" ("Settings survive a restart")
//! and "Invalid settings are refused" (nothing stored, nothing published);
//! plus the settings repository contract against the in-memory fake.

#![allow(clippy::unwrap_used, clippy::expect_used)] // tests may panic on bad test data

use std::sync::Arc;
use std::time::Duration;

use jukelight_application::testing::InMemorySettings;
use jukelight_application::testing::contract::settings_repository_contract;
use jukelight_application::{ChangeError, SettingsRepository, SettingsService};
use jukelight_domain::{Settings, SettingsChange};

const MINUTE: Duration = Duration::from_secs(60);

fn grace(minutes: u64) -> SettingsChange {
    SettingsChange {
        grace_minutes: Some(minutes),
        ..SettingsChange::default()
    }
}

#[test]
fn in_memory_settings_meet_the_contract() {
    settings_repository_contract(&InMemorySettings::default());
}

#[test]
fn settings_survive_a_restart() {
    let repository = Arc::new(InMemorySettings::default());
    let opened = SettingsService::open(repository.clone(), Settings::default).unwrap();
    opened.service.change(grace(5)).unwrap();
    drop(opened);

    let reopened =
        SettingsService::open(repository, || panic!("no seed: settings are stored")).unwrap();
    assert!(!reopened.seeded);
    assert_eq!(reopened.service.current().grace(), 5 * MINUTE);
}

#[test]
fn the_seed_is_stored_once() {
    let repository = Arc::new(InMemorySettings::default());
    let seed = Settings::default().change(grace(3)).unwrap();
    let opened = SettingsService::open(repository.clone(), || seed.clone()).unwrap();
    assert!(opened.seeded);
    assert_eq!(opened.service.current(), seed);
    assert_eq!(repository.load().unwrap(), Some(seed));
}

#[test]
fn a_change_is_stored_and_published() {
    let repository = Arc::new(InMemorySettings::default());
    let opened = SettingsService::open(repository.clone(), Settings::default).unwrap();
    let mut changes = opened.service.subscribe();

    let stored = opened.service.change(grace(5)).unwrap();

    assert_eq!(stored.grace(), 5 * MINUTE);
    assert!(changes.has_changed().unwrap());
    assert_eq!(changes.borrow_and_update().grace(), 5 * MINUTE);
    assert_eq!(repository.load().unwrap().unwrap().grace(), 5 * MINUTE);
}

#[test]
fn grace_period_out_of_range() {
    let repository = Arc::new(InMemorySettings::default());
    let opened = SettingsService::open(repository.clone(), Settings::default).unwrap();
    let mut changes = opened.service.subscribe();
    changes.borrow_and_update();

    let error = opened.service.change(grace(2000)).unwrap_err();

    let ChangeError::Refused(refused) = error else {
        panic!("expected a refusal, got {error:?}");
    };
    assert_eq!(
        refused.to_string(),
        "grace period: expected whole minutes from 0 to 1440"
    );
    assert!(!changes.has_changed().unwrap(), "nothing published");
    assert_eq!(repository.load().unwrap().unwrap().grace(), 10 * MINUTE);
}

#[test]
fn a_failed_save_changes_nothing() {
    let repository = Arc::new(InMemorySettings::default());
    let opened = SettingsService::open(repository.clone(), Settings::default).unwrap();
    let mut changes = opened.service.subscribe();
    changes.borrow_and_update();
    repository.fail_saves(true);

    let error = opened.service.change(grace(5)).unwrap_err();

    assert!(matches!(error, ChangeError::Storage(_)), "{error:?}");
    assert!(!changes.has_changed().unwrap(), "nothing published");
    assert_eq!(opened.service.current().grace(), 10 * MINUTE);
}

#[test]
fn in_memory_admin_meets_the_contract() {
    jukelight_application::testing::contract::admin_repository_contract(
        &jukelight_application::testing::InMemoryAdmin::default(),
    );
}
