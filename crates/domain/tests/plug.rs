//! Spec: configuration, "Stored settings" (the smart plug: its type, and
//! an address with the player's host rules and no port).

#![allow(clippy::unwrap_used, clippy::expect_used)] // tests may panic on bad test data

use jukelight_domain::{Plug, PlugAddress, PlugKind, SettingField, Settings, SettingsChange};

fn plug_change(host: &str) -> SettingsChange {
    SettingsChange {
        plug: Some(Some((PlugKind::ShellyGen2, host.to_owned()))),
        ..SettingsChange::default()
    }
}

#[test]
fn host_names_and_ip_addresses_are_accepted_and_trimmed() {
    for (text, host) in [
        ("192.168.1.60", "192.168.1.60"),
        ("  plug.local ", "plug.local"),
        ("shelly-plug_1", "shelly-plug_1"),
        ("[fd00::60]", "fd00::60"),
    ] {
        assert_eq!(PlugAddress::new(text).unwrap().host(), host, "{text}");
    }
}

#[test]
fn a_port_a_scheme_a_path_or_nothing_is_refused_without_the_value() {
    for text in [
        "",
        "192.168.1.60:80",
        "http://192.168.1.60",
        "192.168.1.60/rpc",
        "a b",
    ] {
        let refused = PlugAddress::new(text).unwrap_err();
        assert_eq!(refused.fields().len(), 1, "{text}");
        assert_eq!(
            refused.fields()[0].field,
            SettingField::PlugAddress,
            "{text}"
        );
        assert!(!refused.fields()[0].reason.contains("192.168"), "{text}");
    }
}

#[test]
fn a_settings_change_sets_keeps_and_clears_the_plug() {
    let with_plug = Settings::default()
        .change(plug_change("192.168.1.60"))
        .unwrap();
    assert_eq!(
        with_plug.plug(),
        Some(&Plug {
            kind: PlugKind::ShellyGen2,
            address: PlugAddress::new("192.168.1.60").unwrap(),
        })
    );

    let kept = with_plug
        .change(SettingsChange {
            grace_minutes: Some(5),
            ..SettingsChange::default()
        })
        .unwrap();
    assert_eq!(kept.plug(), with_plug.plug());

    let cleared = with_plug
        .change(SettingsChange {
            plug: Some(None),
            ..SettingsChange::default()
        })
        .unwrap();
    assert_eq!(cleared.plug(), None);
}

#[test]
fn a_refused_plug_changes_nothing() {
    let refused = Settings::default()
        .change(SettingsChange {
            grace_minutes: Some(5),
            ..plug_change("192.168.1.60:80")
        })
        .unwrap_err();
    assert_eq!(refused.fields().len(), 1);
    assert_eq!(refused.fields()[0].field, SettingField::PlugAddress);
}

#[test]
fn no_plug_by_default_and_the_kind_has_a_stable_name() {
    assert_eq!(Settings::default().plug(), None);
    assert_eq!(PlugKind::ShellyGen2.as_str(), "shelly");
    assert_eq!(PlugKind::from_name("shelly"), Some(PlugKind::ShellyGen2));
    assert_eq!(PlugKind::from_name("other"), None);
}
