//! Configuration from environment variables: the start-up settings, and
//! the seed imported on the first start (spec: configuration, "Import from
//! the environment once" and "Settings that stay in the environment").

#![allow(clippy::unwrap_used, clippy::expect_used)] // tests may panic on bad test data

use std::collections::HashMap;
use std::path::PathBuf;

use jukelight::config::Config;
use jukelight_domain::PlayerAddress;

fn parse(pairs: &[(&str, &str)]) -> Result<Config, String> {
    let env: HashMap<String, String> = pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    Config::from_lookup(|key| env.get(key).cloned()).map_err(|e| e.to_string())
}

#[test]
fn defaults() {
    let config = parse(&[]).unwrap();
    assert_eq!(config.fake_device, None);
    assert_eq!(config.http_port, 8080);
    assert_eq!(config.log_level, "info");
    assert_eq!(config.data_dir, PathBuf::from("/data"));
    assert_eq!(config.brand_assets, PathBuf::from("/brand-assets"));
    assert_eq!(config.seed.settings, jukelight_domain::Settings::default());
    assert_eq!(config.seed.set, Vec::<&str>::new());
}

#[test]
fn bluos_host_is_no_longer_required() {
    let config = parse(&[]).unwrap();
    assert_eq!(config.seed.settings.player(), None);
}

#[test]
fn folders() {
    let config = parse(&[
        ("BRAND_ASSETS_DIR", "/srv/logos"),
        ("DATA_DIR", "/srv/jukelight"),
    ])
    .unwrap();
    assert_eq!(config.brand_assets, PathBuf::from("/srv/logos"));
    assert_eq!(config.data_dir, PathBuf::from("/srv/jukelight"));
}

#[test]
fn explicit_values() {
    let config = parse(&[("HTTP_PORT", "9090"), ("LOG_LEVEL", "debug")]).unwrap();
    assert_eq!(config.http_port, 9090);
    assert_eq!(config.log_level, "debug");
}

#[test]
fn fake_device() {
    let config = parse(&[
        ("JUKELIGHT_DEVICE", "fake:paused"),
        ("BLUOS_HOST", "192.168.1.40"),
    ])
    .unwrap();
    assert_eq!(config.fake_device.as_deref(), Some("paused"));
    // The seed still holds the player: the fake one never replaces it.
    assert!(config.seed.settings.player().is_some());
}

#[test]
fn unknown_fake_scenario() {
    let error = parse(&[("JUKELIGHT_DEVICE", "fake:nope")]).unwrap_err();
    assert!(
        error.contains("playing-with-queue"),
        "should list scenarios: {error}"
    );
}

#[test]
fn unknown_device_kind() {
    let error = parse(&[("JUKELIGHT_DEVICE", "sonos")]).unwrap_err();
    assert!(error.contains("JUKELIGHT_DEVICE"), "{error}");
}

#[test]
fn invalid_http_port() {
    for value in ["0", "70000", "abc"] {
        let error = parse(&[("HTTP_PORT", value)]).unwrap_err();
        assert!(error.contains("HTTP_PORT"), "{value}: {error}");
    }
}

#[test]
fn invalid_log_level() {
    let error = parse(&[("LOG_LEVEL", "loud")]).unwrap_err();
    assert!(error.contains("LOG_LEVEL"), "{error}");
}

#[test]
fn empty_values_count_as_missing() {
    let config = parse(&[("BLUOS_HOST", ""), ("HTTP_PORT", "")]).unwrap();
    assert_eq!(config.http_port, 8080);
    assert_eq!(config.seed.set, Vec::<&str>::new());
}

mod seed {
    use std::time::Duration;

    use super::*;

    #[test]
    fn an_existing_install() {
        let config = parse(&[
            ("BLUOS_HOST", "192.168.1.40"),
            ("DISPLAY_GRACE_MINUTES", "5"),
            ("INPUT_DISPLAY_MINUTES", "80"),
        ])
        .unwrap();
        let settings = &config.seed.settings;
        assert_eq!(
            settings.player(),
            Some(&PlayerAddress::new("192.168.1.40", 11000).unwrap())
        );
        assert_eq!(settings.grace(), Duration::from_mins(5));
        assert_eq!(settings.input_limit(), Duration::from_mins(80));
        assert_eq!(config.seed.warnings, Vec::<String>::new());
        assert_eq!(
            config.seed.set,
            [
                "BLUOS_HOST",
                "DISPLAY_GRACE_MINUTES",
                "INPUT_DISPLAY_MINUTES"
            ]
        );
    }

    #[test]
    fn player_port() {
        let config = parse(&[("BLUOS_HOST", "player.local"), ("BLUOS_PORT", "11001")]).unwrap();
        assert_eq!(
            config.seed.settings.player(),
            Some(&PlayerAddress::new("player.local", 11001).unwrap())
        );
    }

    #[test]
    fn invalid_port_keeps_the_player() {
        let config = parse(&[("BLUOS_HOST", "192.168.1.40"), ("BLUOS_PORT", "abc")]).unwrap();
        assert_eq!(config.seed.settings.player().unwrap().port(), 11000);
        assert_eq!(config.seed.warnings.len(), 1);
        assert!(config.seed.warnings[0].starts_with("BLUOS_PORT"));
    }

    /// Spec: "Invalid value at import".
    #[test]
    fn invalid_minutes_use_the_default() {
        for (key, value) in [
            ("DISPLAY_GRACE_MINUTES", "abc"),
            ("DISPLAY_GRACE_MINUTES", "1441"),
            ("DISPLAY_GRACE_MINUTES", "-1"),
            ("INPUT_DISPLAY_MINUTES", "2.5"),
        ] {
            let config = parse(&[(key, value)]).unwrap();
            assert_eq!(config.seed.settings, jukelight_domain::Settings::default());
            assert_eq!(config.seed.warnings.len(), 1, "{key}={value}");
            assert!(config.seed.warnings[0].starts_with(key), "{key}={value}");
            assert!(
                !config.seed.warnings[0].contains(value),
                "no value in the warning"
            );
        }
    }

    /// Found in review (#64).
    #[test]
    fn invalid_port_without_a_host() {
        let config = parse(&[("BLUOS_PORT", "abc")]).unwrap();
        assert_eq!(config.seed.settings.player(), None);
        assert_eq!(config.seed.warnings.len(), 1);
        assert!(config.seed.warnings[0].starts_with("BLUOS_PORT"));
    }

    /// Found in review (#64): no reported speaker name in the log.
    #[test]
    fn warnings_name_no_speaker() {
        let config = parse(&[("SPEAKER_NAMES", r#"{"Example Portable Speaker": ""}"#)]).unwrap();
        assert_eq!(config.seed.warnings.len(), 1);
        assert!(
            !config.seed.warnings[0].contains("Example"),
            "{}",
            config.seed.warnings[0]
        );
    }

    #[test]
    fn invalid_host() {
        let config = parse(&[("BLUOS_HOST", "http://192.168.1.40/")]).unwrap();
        assert_eq!(config.seed.settings.player(), None);
        assert!(config.seed.warnings[0].starts_with("BLUOS_HOST"));
    }
}

// Spec: configuration, "Import from the environment once": `MA_URL` and
// `MA_TOKEN` are read for the import, both or neither, and never stop the
// start.
mod music_assistant {
    use super::*;

    const TOKEN: &str = "example-token-0123456789";

    #[test]
    fn both_set() {
        let config = parse(&[
            ("BLUOS_HOST", "192.168.1.40"),
            ("MA_URL", "http://192.168.1.50:8095"),
            ("MA_TOKEN", TOKEN),
        ])
        .unwrap();
        assert!(
            !format!("{config:?}").contains(TOKEN),
            "token in Debug output"
        );
        let (address, token) = config
            .seed
            .music_assistant
            .expect("Music Assistant to import");
        assert_eq!(address.as_str(), "http://192.168.1.50:8095");
        assert_eq!(token.expose(), TOKEN);
        assert_eq!(config.seed.music_assistant_warning, None);
    }

    #[test]
    fn neither_set_imports_nothing() {
        let config = parse(&[("BLUOS_HOST", "192.168.1.40")]).unwrap();
        assert_eq!(config.seed.music_assistant, None);
        assert_eq!(config.seed.music_assistant_warning, None);
    }

    #[test]
    fn half_or_invalid_imports_nothing_and_warns_by_name() {
        for pairs in [
            vec![("MA_URL", "http://192.168.1.50:8095")],
            vec![("MA_TOKEN", TOKEN)],
            vec![("MA_URL", "ftp://192.168.1.50"), ("MA_TOKEN", TOKEN)],
            vec![("MA_URL", "192.168.1.50:8095"), ("MA_TOKEN", TOKEN)],
        ] {
            let config = parse(&pairs).unwrap();
            assert_eq!(config.seed.music_assistant, None, "{pairs:?}");
            let warning = config
                .seed
                .music_assistant_warning
                .unwrap_or_else(|| panic!("no warning for {pairs:?}"));
            assert!(
                warning.contains("MA_URL") && warning.contains("MA_TOKEN"),
                "{warning}"
            );
            assert!(!warning.contains(TOKEN), "token in the warning: {warning}");
            assert!(
                !warning.contains("192.168.1.50"),
                "address in the warning: {warning}"
            );
        }
    }
}

// Spec: session-arbitration, "Your names for speakers".
mod speaker_names {
    use jukelight::config::Config;

    fn config(pairs: &[(&str, &str)]) -> Config {
        let mut all = vec![("BLUOS_HOST", "192.168.1.40")];
        all.extend_from_slice(pairs);
        let env: std::collections::HashMap<String, String> = all
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        Config::from_lookup(|key| env.get(key).cloned()).unwrap()
    }

    #[test]
    fn renamed_speakers_and_the_output_speaker() {
        let config = config(&[
            (
                "SPEAKER_NAMES",
                r#"{"Example Portable Speaker": "Kitchen"}"#,
            ),
            ("PLAYER_OUTPUT_NAME", "Example Speaker"),
        ]);
        assert_eq!(
            config
                .seed
                .settings
                .speaker_names()
                .get("Example Portable Speaker")
                .map(String::as_str),
            Some("Kitchen")
        );
        assert_eq!(
            config.seed.settings.output_speaker(),
            Some("Example Speaker")
        );
    }

    #[test]
    fn nothing_set() {
        let config = config(&[]);
        assert!(config.seed.settings.speaker_names().is_empty());
        assert_eq!(config.seed.settings.output_speaker(), None);
    }

    #[test]
    fn invalid_names_are_ignored() {
        // Start-up logs a warning; the kiosk keeps the reported names.
        for value in ["[1, 2]", r#"{"a": 3}"#, "not json"] {
            let config = config(&[("SPEAKER_NAMES", value)]);
            assert!(config.seed.settings.speaker_names().is_empty(), "{value}");
            assert_eq!(config.seed.warnings.len(), 1, "{value}");
            assert!(config.seed.warnings[0].starts_with("SPEAKER_NAMES"));
        }
    }
}
