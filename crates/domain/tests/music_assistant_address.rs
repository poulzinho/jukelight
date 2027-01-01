//! Spec: configuration, "Stored settings" (Music Assistant's address: an
//! `http` or `https` URL with a host and no user name or password).

#![allow(clippy::unwrap_used, clippy::expect_used)] // tests may panic on bad test data

use jukelight_domain::{MusicAssistantAddress, SettingField, Settings, SettingsChange};

fn refused_reasons(text: &str) -> Vec<(SettingField, String)> {
    MusicAssistantAddress::new(text)
        .unwrap_err()
        .fields()
        .iter()
        .map(|field| (field.field, field.reason.clone()))
        .collect()
}

#[test]
fn http_and_https_with_a_host_are_accepted() {
    for (text, host) in [
        ("http://192.168.1.50:8095", "192.168.1.50"),
        ("https://music.example.com", "music.example.com"),
        ("HTTP://Music-Assistant.local:8095", "music-assistant.local"),
        ("http://[fd00::50]:8095", "fd00::50"),
        ("http://192.168.1.50:8095/mass", "192.168.1.50"),
    ] {
        let address = MusicAssistantAddress::new(text).unwrap();
        assert_eq!(address.host(), host, "{text}");
    }
}

#[test]
fn the_address_is_trimmed_and_loses_a_trailing_slash() {
    let address = MusicAssistantAddress::new("  http://192.168.1.50:8095/ ").unwrap();
    assert_eq!(address.as_str(), "http://192.168.1.50:8095");
    let address = MusicAssistantAddress::new("HTTP://192.168.1.50:8095").unwrap();
    assert_eq!(address.as_str(), "http://192.168.1.50:8095");
}

#[test]
fn another_scheme_no_host_user_info_and_spaces_are_refused() {
    for text in [
        "",
        "192.168.1.50:8095",
        "ftp://192.168.1.50",
        "http://",
        "http://:8095",
        "http://user:secret@192.168.1.50:8095",
        "http://example host:8095",
        "http://192.168.1.50:0",
        "http://192.168.1.50:99999",
        "http://192.168.1.50:8095/?token=x",
        "http://192.168.1.50:8095/#x",
        "http://[not-ipv6]:8095",
    ] {
        let reasons = refused_reasons(text);
        assert_eq!(reasons.len(), 1, "{text}");
        assert_eq!(reasons[0].0, SettingField::MusicAssistantAddress, "{text}");
    }
}

#[test]
fn a_refusal_never_repeats_the_address() {
    let (_, reason) = refused_reasons("http://user:example-password@192.168.1.50:8095").remove(0);
    assert!(!reason.contains("example-password"), "{reason}");
    assert!(!reason.contains("192.168.1.50"), "{reason}");
}

#[test]
fn a_settings_change_sets_and_clears_the_address() {
    let connected = Settings::default()
        .change(SettingsChange {
            music_assistant: Some(Some("http://192.168.1.50:8095".into())),
            ..SettingsChange::default()
        })
        .unwrap();
    assert_eq!(
        connected
            .music_assistant()
            .map(MusicAssistantAddress::as_str),
        Some("http://192.168.1.50:8095")
    );

    let kept = connected
        .change(SettingsChange {
            grace_minutes: Some(5),
            ..SettingsChange::default()
        })
        .unwrap();
    assert_eq!(kept.music_assistant(), connected.music_assistant());

    let cleared = connected
        .change(SettingsChange {
            music_assistant: Some(None),
            ..SettingsChange::default()
        })
        .unwrap();
    assert_eq!(cleared.music_assistant(), None);
}

#[test]
fn a_refused_address_changes_nothing() {
    let refused = Settings::default()
        .change(SettingsChange {
            music_assistant: Some(Some("ftp://192.168.1.50".into())),
            grace_minutes: Some(5),
            ..SettingsChange::default()
        })
        .unwrap_err();
    assert_eq!(refused.fields().len(), 1);
    assert_eq!(
        refused.fields()[0].field,
        SettingField::MusicAssistantAddress
    );
}

#[test]
fn no_connection_by_default() {
    assert_eq!(Settings::default().music_assistant(), None);
}

/// Found in review (#70): a numeric host must be an IPv4 address.
#[test]
fn an_invalid_numeric_host_is_refused() {
    for text in [
        "http://192.168.1.999:8095",
        "http://192.168.001.050:8095",
        "http://999:8095",
        "http://example.1:8095",
    ] {
        assert_eq!(refused_reasons(text).len(), 1, "{text}");
    }
    assert!(MusicAssistantAddress::new("http://1example.local:8095").is_ok());
}

/// Found in review (#70): the stored IPv6 address is canonical, as the
/// stream URLs it is compared with are.
#[test]
fn an_ipv6_address_is_stored_in_its_canonical_form() {
    let address = MusicAssistantAddress::new("http://[FD00:0:0:0:0:0:0:50]:8095").unwrap();
    assert_eq!(address.host(), "fd00::50");
    assert_eq!(address.as_str(), "http://[fd00::50]:8095");
}

/// Found in review (#70): URL parsers read a last label that is a number
/// in any form (hexadecimal too) as part of an IPv4 address, so such a host
/// must be a dotted decimal IPv4 address.
#[test]
fn hexadecimal_and_short_numeric_hosts_are_refused() {
    for text in [
        "http://0xc0a80132:8095",
        "http://0XC0A80132:8095",
        "http://192.168.1.0x32:8095",
        "http://example.0x1:8095",
        "http://3232235826:8095",
        "http://192.168.306:8095",
        "http://0x:8095",
    ] {
        assert_eq!(refused_reasons(text).len(), 1, "{text}");
    }
    for text in [
        "http://0xexample.local:8095",
        "http://music.example.com:8095",
    ] {
        assert!(MusicAssistantAddress::new(text).is_ok(), "{text}");
    }
}
