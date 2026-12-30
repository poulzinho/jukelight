//! Spec: configuration, "Import from the environment once", "Stored
//! settings" ("Defaults on a fresh start"), and "Settings that stay in the
//! environment" ("Fake player", "Unusable data folder").

#![allow(clippy::unwrap_used, clippy::expect_used)] // tests may panic on bad test data

use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use jukelight::config::Config;
use jukelight::settings::{self, Message};
use jukelight_domain::{PlayerAddress, Settings};

fn config(data_dir: &Path, pairs: &[(&str, &str)]) -> Config {
    let mut env: HashMap<String, String> = pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    env.insert("DATA_DIR".into(), data_dir.display().to_string());
    Config::from_lookup(|key| env.get(key).cloned()).unwrap()
}

#[test]
fn an_existing_install_upgrades() {
    let folder = tempfile::tempdir().unwrap();
    let opened = settings::open(&config(
        folder.path(),
        &[
            ("BLUOS_HOST", "192.168.1.40"),
            ("DISPLAY_GRACE_MINUTES", "5"),
        ],
    ))
    .unwrap();

    let current = opened.service.current();
    assert_eq!(
        current.player(),
        Some(&PlayerAddress::new("192.168.1.40", 11000).unwrap())
    );
    assert_eq!(current.grace(), Duration::from_mins(5));
    assert!(matches!(&opened.messages[0], Message::Info(m) if m.starts_with("imported")));
}

#[test]
fn the_environment_changes_after_the_import() {
    let folder = tempfile::tempdir().unwrap();
    drop(settings::open(&config(folder.path(), &[("BLUOS_HOST", "192.168.1.40")])).unwrap());

    let opened = settings::open(&config(folder.path(), &[("BLUOS_HOST", "192.168.1.41")])).unwrap();

    assert_eq!(
        opened.service.current().player().unwrap().host(),
        "192.168.1.40"
    );
    assert_eq!(
        opened.messages,
        [Message::Warn(
            "BLUOS_HOST is set but ignored; change the player in the admin app".into()
        )]
    );
}

#[test]
fn invalid_value_at_import() {
    let folder = tempfile::tempdir().unwrap();
    let opened =
        settings::open(&config(folder.path(), &[("DISPLAY_GRACE_MINUTES", "abc")])).unwrap();

    assert_eq!(opened.service.current().grace(), Duration::from_mins(10));
    assert!(
        opened
            .messages
            .iter()
            .any(|m| matches!(m, Message::Warn(w) if w.starts_with("DISPLAY_GRACE_MINUTES")))
    );
}

#[test]
fn defaults_on_a_fresh_start() {
    let folder = tempfile::tempdir().unwrap();
    let opened = settings::open(&config(folder.path(), &[])).unwrap();
    assert_eq!(opened.service.current(), Settings::default());
}

#[test]
fn fake_player_leaves_the_stored_player() {
    let folder = tempfile::tempdir().unwrap();
    drop(settings::open(&config(folder.path(), &[("BLUOS_HOST", "192.168.1.40")])).unwrap());

    let opened = settings::open(&config(
        folder.path(),
        &[("JUKELIGHT_DEVICE", "fake:playing-with-queue")],
    ))
    .unwrap();

    assert_eq!(
        opened.service.current().player().unwrap().host(),
        "192.168.1.40"
    );
}

#[test]
fn unusable_data_folder() {
    let folder = tempfile::tempdir().unwrap();
    let missing = folder.path().join("missing");
    let error = settings::open(&config(&missing, &[]))
        .err()
        .unwrap()
        .to_string();
    assert!(error.starts_with("DATA_DIR: "), "{error}");
    assert!(error.contains("missing"), "{error}");
}

mod music_assistant_import {
    //! Spec: configuration, "Import from the environment once", for
    //! `MA_URL` and `MA_TOKEN`.

    use super::*;
    use jukelight_adapter_sqlite::{DATABASE_FILE, Database};
    use jukelight_application::{Secret, SecretName, SecretStore, SecretValue, SettingsRepository};

    const URL: &str = "http://192.168.1.50:8095";
    const TOKEN: &str = "example-token-1234567890";

    /// A data folder as the previous version left it: settings stored in
    /// document version 1, with the player at 192.168.1.40.
    fn stored_by_the_previous_version(folder: &Path) {
        drop(Database::open(folder).unwrap());
        rusqlite::Connection::open(folder.join(DATABASE_FILE))
            .unwrap()
            .execute(
                "INSERT INTO settings (id, version, document) VALUES (1, 1, \
                 '{\"player\": {\"host\": \"192.168.1.40\", \"port\": 11000}, \"graceMinutes\": 5, \
                 \"inputLimitMinutes\": 90, \"speakerNames\": {}, \"outputSpeaker\": null}')",
                [],
            )
            .unwrap();
    }

    fn token(opened: &settings::Opened) -> SecretValue {
        opened.secrets.get(SecretName::MusicAssistantToken).unwrap()
    }

    fn texts(opened: &settings::Opened) -> String {
        opened
            .messages
            .iter()
            .map(|message| match message {
                Message::Info(text) | Message::Warn(text) => text.as_str(),
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn an_install_with_stored_settings_upgrades() {
        let folder = tempfile::tempdir().unwrap();
        stored_by_the_previous_version(folder.path());

        let opened = settings::open(&config(
            folder.path(),
            &[
                ("MA_URL", URL),
                ("MA_TOKEN", TOKEN),
                ("BLUOS_HOST", "192.168.1.41"),
            ],
        ))
        .unwrap();

        let current = opened.service.current();
        assert_eq!(
            current.player(),
            Some(&PlayerAddress::new("192.168.1.40", 11000).unwrap()),
            "the stored settings stay as they were"
        );
        assert_eq!(current.grace(), Duration::from_mins(5));
        assert_eq!(current.music_assistant().unwrap().as_str(), URL);
        assert_eq!(token(&opened), SecretValue::Set(Secret::new(TOKEN)));
        assert!(!opened.database.stored_before_music_assistant().unwrap());

        let texts = texts(&opened);
        assert!(texts.contains("imported MA_URL and MA_TOKEN"), "{texts}");
        assert!(texts.contains("BLUOS_HOST is set but ignored"), "{texts}");
        assert!(!texts.contains("MA_URL is set but ignored"), "{texts}");
        assert!(!texts.contains(TOKEN) && !texts.contains(URL), "{texts}");
    }

    #[test]
    fn music_assistant_in_the_environment_after_the_import() {
        let folder = tempfile::tempdir().unwrap();
        stored_by_the_previous_version(folder.path());
        drop(
            settings::open(&config(
                folder.path(),
                &[("MA_URL", URL), ("MA_TOKEN", TOKEN)],
            ))
            .unwrap(),
        );

        let opened = settings::open(&config(
            folder.path(),
            &[
                ("MA_URL", "http://192.168.1.51:8095"),
                ("MA_TOKEN", "example-token-other"),
            ],
        ))
        .unwrap();

        assert_eq!(
            opened.service.current().music_assistant().unwrap().as_str(),
            URL
        );
        assert_eq!(token(&opened), SecretValue::Set(Secret::new(TOKEN)));
        let texts = texts(&opened);
        assert!(
            texts.contains("MA_URL is set but ignored; change Music Assistant in the admin app"),
            "{texts}"
        );
        assert!(texts.contains("MA_TOKEN is set but ignored"), "{texts}");
    }

    #[test]
    fn an_upgrade_without_music_assistant_is_marked_as_done() {
        let folder = tempfile::tempdir().unwrap();
        stored_by_the_previous_version(folder.path());
        drop(settings::open(&config(folder.path(), &[])).unwrap());

        let opened = settings::open(&config(
            folder.path(),
            &[("MA_URL", URL), ("MA_TOKEN", TOKEN)],
        ))
        .unwrap();
        assert_eq!(opened.service.current().music_assistant(), None);
        assert_eq!(token(&opened), SecretValue::NotSet);
        assert!(texts(&opened).contains("MA_URL is set but ignored"));
    }

    #[test]
    fn a_fresh_start_imports_music_assistant_with_the_rest() {
        let folder = tempfile::tempdir().unwrap();
        let opened = settings::open(&config(
            folder.path(),
            &[
                ("BLUOS_HOST", "192.168.1.40"),
                ("MA_URL", URL),
                ("MA_TOKEN", TOKEN),
            ],
        ))
        .unwrap();
        let current = opened.service.current();
        assert!(current.player().is_some());
        assert_eq!(current.music_assistant().unwrap().as_str(), URL);
        assert_eq!(token(&opened), SecretValue::Set(Secret::new(TOKEN)));
    }

    #[test]
    fn only_half_of_the_music_assistant_settings() {
        for pairs in [
            vec![("BLUOS_HOST", "192.168.1.40"), ("MA_URL", URL)],
            vec![("BLUOS_HOST", "192.168.1.40"), ("MA_TOKEN", TOKEN)],
            vec![
                ("BLUOS_HOST", "192.168.1.40"),
                ("MA_URL", "ftp://192.168.1.50"),
                ("MA_TOKEN", TOKEN),
            ],
        ] {
            let folder = tempfile::tempdir().unwrap();
            let opened = settings::open(&config(folder.path(), &pairs)).unwrap();
            let current = opened.service.current();
            assert!(current.player().is_some(), "the rest is stored: {pairs:?}");
            assert_eq!(current.music_assistant(), None, "{pairs:?}");
            assert_eq!(token(&opened), SecretValue::NotSet, "{pairs:?}");
            let warning = opened
                .messages
                .iter()
                .find_map(|message| match message {
                    Message::Warn(text) if text.contains("MA_URL") => Some(text.clone()),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("no warning for {pairs:?}"));
            assert!(warning.contains("MA_TOKEN"), "{warning}");
            assert!(
                !warning.contains(TOKEN) && !warning.contains("192.168.1.50"),
                "{warning}"
            );
        }
    }

    #[test]
    fn half_of_the_settings_also_warns_when_upgrading() {
        let folder = tempfile::tempdir().unwrap();
        stored_by_the_previous_version(folder.path());
        let opened = settings::open(&config(folder.path(), &[("MA_URL", URL)])).unwrap();
        assert_eq!(opened.service.current().music_assistant(), None);
        let texts = texts(&opened);
        assert!(
            texts.contains("MA_URL") && texts.contains("MA_TOKEN"),
            "{texts}"
        );
    }

    /// Spec: configuration, "Stored settings" ("Music Assistant connection
    /// survives a restart").
    #[test]
    fn the_connection_survives_a_restart() {
        use jukelight_application::MusicAssistantConnection;
        use jukelight_domain::MusicAssistantAddress;
        use std::sync::Arc;

        let folder = tempfile::tempdir().unwrap();
        let opened = settings::open(&config(folder.path(), &[])).unwrap();
        let connection = MusicAssistantConnection::new(
            Arc::new(opened.service),
            Arc::clone(&opened.secrets) as Arc<dyn SecretStore>,
            Arc::clone(&opened.secrets) as _,
        )
        .unwrap();
        connection
            .store(
                &MusicAssistantAddress::new(URL).unwrap(),
                &Secret::new(TOKEN),
            )
            .unwrap();
        drop(connection);
        drop(opened.secrets);

        let reopened = settings::open(&config(folder.path(), &[])).unwrap();
        assert_eq!(
            reopened
                .service
                .current()
                .music_assistant()
                .unwrap()
                .as_str(),
            URL
        );
        assert_eq!(token(&reopened), SecretValue::Set(Secret::new(TOKEN)));
    }
}
