//! Spec: configuration, "Stored settings" (defaults and limits) and
//! "Invalid settings are refused".

#![allow(clippy::unwrap_used, clippy::expect_used)] // tests may panic on bad test data

use std::collections::BTreeMap;
use std::time::Duration;

use jukelight_domain::{PlayerAddress, SettingField, Settings, SettingsChange};

const MINUTE: Duration = Duration::from_secs(60);

fn names(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(from, to)| ((*from).to_owned(), (*to).to_owned()))
        .collect()
}

#[test]
fn defaults_on_a_fresh_start() {
    let settings = Settings::default();
    assert_eq!(settings.player(), None);
    assert_eq!(settings.grace(), 10 * MINUTE);
    assert_eq!(settings.input_limit(), 90 * MINUTE);
    assert!(settings.speaker_names().is_empty());
    assert_eq!(settings.output_speaker(), None);
}

#[test]
fn a_valid_change_applies_every_field() {
    let settings = Settings::default()
        .change(SettingsChange {
            player: Some(Some(("192.168.1.40".into(), 11000))),
            grace_minutes: Some(5),
            input_limit_minutes: Some(0),
            speaker_names: Some(names(&[("Example Portable Speaker", " Kitchen ")])),
            output_speaker: Some(Some(" Example Speaker ".into())),
            music_assistant: None,
            plug: None,
        })
        .unwrap();
    assert_eq!(
        settings.player(),
        Some(&PlayerAddress::new("192.168.1.40", 11000).unwrap())
    );
    assert_eq!(settings.grace(), 5 * MINUTE);
    assert_eq!(settings.input_limit(), Duration::ZERO);
    assert_eq!(
        settings.speaker_names(),
        &names(&[("Example Portable Speaker", "Kitchen")])
    );
    assert_eq!(settings.output_speaker(), Some("Example Speaker"));
}

#[test]
fn an_empty_change_keeps_everything() {
    let before = Settings::default()
        .change(SettingsChange {
            grace_minutes: Some(5),
            ..SettingsChange::default()
        })
        .unwrap();
    assert_eq!(before.change(SettingsChange::default()).unwrap(), before);
}

#[test]
fn limits_are_inclusive() {
    for minutes in [0, 1440] {
        let settings = Settings::default()
            .change(SettingsChange {
                grace_minutes: Some(minutes),
                input_limit_minutes: Some(minutes),
                ..SettingsChange::default()
            })
            .unwrap();
        assert_eq!(settings.grace(), Duration::from_secs(minutes * 60));
    }
}

#[test]
fn grace_period_out_of_range() {
    let refused = Settings::default()
        .change(SettingsChange {
            grace_minutes: Some(2000),
            ..SettingsChange::default()
        })
        .unwrap_err();
    assert_eq!(
        refused.to_string(),
        "grace period: expected whole minutes from 0 to 1440"
    );
    assert_eq!(refused.fields()[0].field, SettingField::Grace);
}

#[test]
fn audio_input_limit_out_of_range() {
    let refused = Settings::default()
        .change(SettingsChange {
            input_limit_minutes: Some(1441),
            ..SettingsChange::default()
        })
        .unwrap_err();
    assert_eq!(
        refused.to_string(),
        "audio input limit: expected whole minutes from 0 to 1440"
    );
}

#[test]
fn empty_player_address() {
    let refused = Settings::default()
        .change(SettingsChange {
            player: Some(Some(("  ".into(), 11000))),
            ..SettingsChange::default()
        })
        .unwrap_err();
    assert_eq!(refused.to_string(), "player address: required");
}

#[test]
fn player_address_with_a_scheme_or_path() {
    for host in [
        "http://192.168.1.40",
        "192.168.1.40/Status",
        "example player",
        "192.168.1.40:11000",
        "example-player.local:11000",
        "[192.168.1.40]",
    ] {
        let refused = PlayerAddress::new(host, 11000).unwrap_err();
        assert_eq!(
            refused.fields()[0].field,
            SettingField::PlayerAddress,
            "{host}"
        );
    }
}

/// Found in review (#65): characters a URL reads as delimiters or decodes.
#[test]
fn player_address_with_url_characters() {
    for host in [
        "192.168.1.40\\SyncStatus",
        "example%2eplayer.local",
        "example\tplayer.local",
        "player\u{0}",
        "exämple-player.local",
    ] {
        assert!(PlayerAddress::new(host, 11000).is_err(), "{host:?}");
    }
    for host in ["example-player.local", "Example_Player", "192.168.1.40"] {
        assert!(PlayerAddress::new(host, 11000).is_ok(), "{host}");
    }
}

#[test]
fn ipv6_addresses() {
    for host in ["fd00::40", "[fd00::40]", " [fd00::40] "] {
        let address = PlayerAddress::new(host, 11000).unwrap();
        assert_eq!(address.host(), "fd00::40", "{host}");
    }
}

/// Found in review (#64): both parts of a player are refused at once.
#[test]
fn empty_host_and_port_zero() {
    let refused = Settings::default()
        .change(SettingsChange {
            player: Some(Some((String::new(), 0))),
            ..SettingsChange::default()
        })
        .unwrap_err();
    let fields: Vec<_> = refused.fields().iter().map(|f| f.field).collect();
    assert_eq!(
        fields,
        [SettingField::PlayerAddress, SettingField::PlayerPort]
    );
}

#[test]
fn player_port_zero() {
    let refused = PlayerAddress::new("192.168.1.40", 0).unwrap_err();
    assert_eq!(
        refused.to_string(),
        "player port: expected a port number from 1 to 65535"
    );
}

#[test]
fn player_address_is_trimmed() {
    let address = PlayerAddress::new(" example-player.local ", 11000).unwrap();
    assert_eq!(address.host(), "example-player.local");
    assert_eq!(address.port(), 11000);
}

#[test]
fn no_player() {
    let settings = Settings::default()
        .change(SettingsChange {
            player: Some(Some(("192.168.1.40".into(), 11000))),
            ..SettingsChange::default()
        })
        .unwrap()
        .change(SettingsChange {
            player: Some(None),
            ..SettingsChange::default()
        })
        .unwrap();
    assert_eq!(settings.player(), None);
}

#[test]
fn too_long_a_speaker_name() {
    let long = "x".repeat(65);
    let refused = Settings::default()
        .change(SettingsChange {
            speaker_names: Some(names(&[("Example Portable Speaker", &long)])),
            ..SettingsChange::default()
        })
        .unwrap_err();
    assert_eq!(refused.fields()[0].field, SettingField::SpeakerNames);
    assert!(refused.to_string().starts_with("speaker names: "));
}

/// Found in review (#64): a refusal never repeats a value, so it can be logged.
#[test]
fn refusals_name_no_speaker() {
    for name in [" ".to_owned(), "x".repeat(65)] {
        let refused = Settings::default()
            .change(SettingsChange {
                speaker_names: Some(names(&[("Example Portable Speaker", &name)])),
                ..SettingsChange::default()
            })
            .unwrap_err();
        assert!(!refused.to_string().contains("Example"), "{refused}");
    }
}

/// Found in review (#64): the reported name is the lookup key, kept as is.
#[test]
fn reported_name_with_spaces() {
    let settings = Settings::default()
        .change(SettingsChange {
            speaker_names: Some(names(&[(" Example Speaker", " Kitchen ")])),
            ..SettingsChange::default()
        })
        .unwrap();
    assert_eq!(
        settings.speaker_names(),
        &names(&[(" Example Speaker", "Kitchen")])
    );
}

#[test]
fn empty_speaker_name() {
    let refused = Settings::default()
        .change(SettingsChange {
            speaker_names: Some(names(&[("Example Portable Speaker", " ")])),
            ..SettingsChange::default()
        })
        .unwrap_err();
    assert_eq!(refused.fields()[0].field, SettingField::SpeakerNames);
}

#[test]
fn too_many_speaker_names() {
    let many: BTreeMap<String, String> = (0..51)
        .map(|i| (format!("Example Speaker {i}"), format!("Room {i}")))
        .collect();
    let refused = Settings::default()
        .change(SettingsChange {
            speaker_names: Some(many),
            ..SettingsChange::default()
        })
        .unwrap_err();
    assert_eq!(refused.to_string(), "speaker names: at most 50");
}

#[test]
fn sixty_four_characters_is_fine() {
    let name = "x".repeat(64);
    let settings = Settings::default()
        .change(SettingsChange {
            speaker_names: Some(names(&[("Example Portable Speaker", &name)])),
            output_speaker: Some(Some(name.clone())),
            ..SettingsChange::default()
        })
        .unwrap();
    assert_eq!(settings.output_speaker(), Some(name.as_str()));
}

#[test]
fn too_long_an_output_speaker() {
    let refused = Settings::default()
        .change(SettingsChange {
            output_speaker: Some(Some("x".repeat(65))),
            ..SettingsChange::default()
        })
        .unwrap_err();
    assert_eq!(refused.to_string(), "output speaker: at most 64 characters");
}

#[test]
fn blank_output_speaker_means_none() {
    let settings = Settings::default()
        .change(SettingsChange {
            output_speaker: Some(Some("Example Speaker".into())),
            ..SettingsChange::default()
        })
        .unwrap()
        .change(SettingsChange {
            output_speaker: Some(Some("  ".into())),
            ..SettingsChange::default()
        })
        .unwrap();
    assert_eq!(settings.output_speaker(), None);
}

#[test]
fn a_refused_change_names_every_refused_field() {
    let refused = Settings::default()
        .change(SettingsChange {
            player: Some(Some((String::new(), 11000))),
            grace_minutes: Some(2000),
            ..SettingsChange::default()
        })
        .unwrap_err();
    let fields: Vec<_> = refused.fields().iter().map(|f| f.field).collect();
    assert_eq!(fields, [SettingField::PlayerAddress, SettingField::Grace]);
    assert_eq!(
        refused.to_string(),
        "player address: required; grace period: expected whole minutes from 0 to 1440"
    );
}
