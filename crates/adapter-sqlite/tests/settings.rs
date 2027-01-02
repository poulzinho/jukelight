//! The settings repository contract against SQLite, and what only a file
//! can show: settings survive reopening, the schema is versioned, and a
//! folder that can't be written is reported.

#![allow(clippy::unwrap_used, clippy::expect_used)] // tests may panic on bad test data

use jukelight_adapter_sqlite::{DATABASE_FILE, Database, OpenError};
use jukelight_application::SettingsRepository;
use jukelight_application::testing::contract::settings_repository_contract;
use jukelight_domain::{Settings, SettingsChange};

#[test]
fn sqlite_settings_meet_the_contract() {
    let folder = tempfile::tempdir().unwrap();
    settings_repository_contract(&Database::open(folder.path()).unwrap());
}

#[test]
fn settings_survive_reopening() {
    let folder = tempfile::tempdir().unwrap();
    let settings = Settings::default()
        .change(SettingsChange {
            player: Some(Some(("192.168.1.40".into(), 11000))),
            grace_minutes: Some(5),
            ..SettingsChange::default()
        })
        .unwrap();
    Database::open(folder.path())
        .unwrap()
        .save(&settings)
        .unwrap();

    let reopened = Database::open(folder.path()).unwrap();

    assert_eq!(reopened.load().unwrap(), Some(settings));
    assert!(folder.path().join(DATABASE_FILE).is_file());
}

#[test]
fn reopening_keeps_the_schema() {
    let folder = tempfile::tempdir().unwrap();
    let first = Database::open(folder.path())
        .unwrap()
        .schema_version()
        .unwrap();
    let second = Database::open(folder.path())
        .unwrap()
        .schema_version()
        .unwrap();
    assert!(first >= 1);
    assert_eq!(first, second);
}

#[test]
fn a_missing_folder_is_reported() {
    let folder = tempfile::tempdir().unwrap();
    let missing = folder.path().join("missing");
    let error = Database::open(&missing).unwrap_err();
    assert!(matches!(error, OpenError::Folder { .. }), "{error:?}");
    assert!(error.to_string().contains("missing"), "{error}");
}

#[cfg(unix)]
#[test]
fn a_read_only_folder_is_reported() {
    use std::os::unix::fs::PermissionsExt;

    let folder = tempfile::tempdir().unwrap();
    std::fs::set_permissions(folder.path(), std::fs::Permissions::from_mode(0o500)).unwrap();
    let result = Database::open(folder.path());
    std::fs::set_permissions(folder.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    assert!(
        matches!(result, Err(OpenError::Folder { .. })),
        "{:?}",
        result.err()
    );
}

#[test]
fn a_damaged_document_is_an_error_not_settings() {
    let folder = tempfile::tempdir().unwrap();
    drop(Database::open(folder.path()).unwrap());
    let connection = rusqlite::Connection::open(folder.path().join(DATABASE_FILE)).unwrap();
    connection
        .execute(
            "INSERT INTO settings (id, version, document) VALUES (1, 1, '{\"graceMinutes\": 2000}')",
            [],
        )
        .unwrap();
    drop(connection);

    let error = Database::open(folder.path()).unwrap().load().unwrap_err();

    assert!(error.to_string().contains("damaged"), "{error}");
}

/// Found in review (#64): checking the folder leaves other files alone.
#[test]
fn an_existing_probe_file_stays() {
    let folder = tempfile::tempdir().unwrap();
    let existing = folder.path().join(".jukelight-write-test");
    std::fs::write(&existing, b"keep me").unwrap();
    drop(Database::open(folder.path()).unwrap());
    assert_eq!(std::fs::read(&existing).unwrap(), b"keep me");
}

/// Found in review (#64): a damaged stored speaker name stays out of the error.
#[test]
fn a_storage_error_names_no_speaker() {
    let folder = tempfile::tempdir().unwrap();
    drop(Database::open(folder.path()).unwrap());
    let connection = rusqlite::Connection::open(folder.path().join(DATABASE_FILE)).unwrap();
    connection
        .execute(
            "INSERT INTO settings (id, version, document) VALUES (1, 1, \
             '{\"player\": null, \"graceMinutes\": 10, \"inputLimitMinutes\": 90, \
             \"speakerNames\": {\"Example Portable Speaker\": \"\"}, \"outputSpeaker\": null}')",
            [],
        )
        .unwrap();
    drop(connection);

    let error = Database::open(folder.path()).unwrap().load().unwrap_err();

    assert!(error.to_string().contains("invalid"), "{error}");
    assert!(!error.to_string().contains("Example"), "{error}");
}

#[test]
fn sqlite_admin_meets_the_contract() {
    let folder = tempfile::tempdir().unwrap();
    jukelight_application::testing::contract::admin_repository_contract(
        &Database::open(folder.path()).unwrap(),
    );
}

#[test]
fn the_admin_survives_reopening() {
    use jukelight_application::{AdminAccount, AdminRepository, NewSession};
    let folder = tempfile::tempdir().unwrap();
    let account = AdminAccount {
        id: "example-id".into(),
        username: "admin".into(),
        password_hash: "example-hash".into(),
    };
    let session = NewSession {
        token_hash: "example-session-hash".into(),
        expires_at: jukelight_domain::Timestamp::from_millis(u64::MAX / 2),
    };
    Database::open(folder.path())
        .unwrap()
        .create_admin(&account, &session)
        .unwrap();
    let reopened = Database::open(folder.path()).unwrap();
    assert_eq!(reopened.admin().unwrap(), Some(account));
    assert!(reopened.session("example-session-hash").unwrap().is_some());
}

/// Spec: administration, "Create the admin" ("Password at rest").
#[test]
fn password_at_rest() {
    use std::sync::Arc;

    use jukelight_application::testing::FixedClock;
    use jukelight_application::{AdminService, NewAdmin};

    // Made at run time: a test password is never written in the code.
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).unwrap();
    let password: String = bytes
        .iter()
        .map(|byte| char::from(b'a' + byte % 26))
        .collect();
    let folder = tempfile::tempdir().unwrap();
    let database = Arc::new(Database::open(folder.path()).unwrap());
    let (_settings, receiver) = tokio::sync::watch::channel(Settings::default());
    let service = AdminService::new(database, receiver, false, Arc::new(FixedClock::at(0)));
    let code = service.setup(true).unwrap().code.unwrap();
    service
        .create_admin(
            std::net::Ipv4Addr::LOCALHOST.into(),
            &NewAdmin {
                username: "admin".into(),
                password: password.clone(),
                code: Some(code),
            },
        )
        .unwrap();
    drop(service);

    for entry in std::fs::read_dir(folder.path()).unwrap() {
        let bytes = std::fs::read(entry.unwrap().path()).unwrap();
        assert!(
            !bytes.windows(16).any(|w| w == password.as_bytes()),
            "the password is in a file of the data folder"
        );
    }
}

/// Found in review (#65): sessions are read through the admin, so check
/// the table itself after removing the admin.
#[test]
fn removing_the_admin_deletes_the_session_rows() {
    use jukelight_application::{AdminAccount, AdminRepository, NewSession};
    let folder = tempfile::tempdir().unwrap();
    let database = Database::open(folder.path()).unwrap();
    let session = NewSession {
        token_hash: "example-session-hash".into(),
        expires_at: jukelight_domain::Timestamp::from_millis(u64::MAX / 2),
    };
    let account = AdminAccount {
        id: "example-id".into(),
        username: "admin".into(),
        password_hash: "example-hash".into(),
    };
    assert!(database.create_admin(&account, &session).unwrap());
    database.remove_admin().unwrap();
    drop(database);

    let connection = rusqlite::Connection::open(folder.path().join(DATABASE_FILE)).unwrap();
    let rows: i64 = connection
        .query_row("SELECT COUNT(*) FROM sessions", [], |row| row.get(0))
        .unwrap();
    assert_eq!(rows, 0);
}

/// Spec: configuration, "Import from the environment once" ("An install
/// with stored settings upgrades"): a version 1 document still loads, and
/// says it comes from before the stored Music Assistant connection.
#[test]
fn a_version_1_document_loads_and_says_it_predates_music_assistant() {
    let folder = tempfile::tempdir().unwrap();
    drop(Database::open(folder.path()).unwrap());
    let connection = rusqlite::Connection::open(folder.path().join(DATABASE_FILE)).unwrap();
    connection
        .execute(
            "INSERT INTO settings (id, version, document) VALUES (1, 1, \
             '{\"player\": {\"host\": \"192.168.1.40\", \"port\": 11000}, \"graceMinutes\": 5, \
             \"inputLimitMinutes\": 90, \"speakerNames\": {}, \"outputSpeaker\": null}')",
            [],
        )
        .unwrap();
    drop(connection);

    let database = Database::open(folder.path()).unwrap();
    let loaded = database.load().unwrap().unwrap();
    assert_eq!(loaded.grace().as_secs(), 5 * 60);
    assert_eq!(loaded.music_assistant(), None);
    assert!(database.stored_before_music_assistant().unwrap());

    database.save(&loaded).unwrap();
    assert!(!database.stored_before_music_assistant().unwrap());
    let version: u32 = rusqlite::Connection::open(folder.path().join(DATABASE_FILE))
        .unwrap()
        .query_row("SELECT version FROM settings WHERE id = 1", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(version, 3, "saved in the current version");
}

#[test]
fn an_empty_database_does_not_predate_music_assistant() {
    let folder = tempfile::tempdir().unwrap();
    let database = Database::open(folder.path()).unwrap();
    assert!(!database.stored_before_music_assistant().unwrap());
}

#[test]
fn an_unknown_version_is_still_refused() {
    let folder = tempfile::tempdir().unwrap();
    drop(Database::open(folder.path()).unwrap());
    rusqlite::Connection::open(folder.path().join(DATABASE_FILE))
        .unwrap()
        .execute(
            "INSERT INTO settings (id, version, document) VALUES (1, 4, '{}')",
            [],
        )
        .unwrap();
    let error = Database::open(folder.path()).unwrap().load().unwrap_err();
    assert!(error.to_string().contains("version 4"), "{error}");
}

/// Spec: configuration, "Stored settings" ("Plug settings survive a
/// restart"), and documents of versions 1 and 2 still loading.
#[test]
fn the_plug_survives_reopening_and_older_documents_load_without_one() {
    use jukelight_domain::PlugKind;

    let folder = tempfile::tempdir().unwrap();
    let with_plug = Settings::default()
        .change(SettingsChange {
            plug: Some(Some((PlugKind::ShellyGen2, "192.168.1.60".into()))),
            ..SettingsChange::default()
        })
        .unwrap();
    Database::open(folder.path())
        .unwrap()
        .save(&with_plug)
        .unwrap();
    assert_eq!(
        Database::open(folder.path()).unwrap().load().unwrap(),
        Some(with_plug)
    );

    for version in [1, 2] {
        let folder = tempfile::tempdir().unwrap();
        drop(Database::open(folder.path()).unwrap());
        rusqlite::Connection::open(folder.path().join(DATABASE_FILE))
            .unwrap()
            .execute(
                "INSERT INTO settings (id, version, document) VALUES (1, ?1, \
                 '{\"player\": null, \"graceMinutes\": 10, \"inputLimitMinutes\": 90, \
                 \"speakerNames\": {}, \"outputSpeaker\": null}')",
                [version],
            )
            .unwrap();
        let loaded = Database::open(folder.path())
            .unwrap()
            .load()
            .unwrap()
            .unwrap();
        assert_eq!(loaded.plug(), None, "version {version}");
    }
}

/// Spec: plug, "The agent token", against SQLite: the contract, and only the
/// hash on disk.
#[test]
fn sqlite_agent_token_meets_the_contract_and_keeps_only_the_hash() {
    use std::sync::Arc;

    use jukelight_application::AgentTokens;
    use jukelight_application::testing::FixedClock;
    use jukelight_application::testing::contract::agent_token_repository_contract;

    let folder = tempfile::tempdir().unwrap();
    agent_token_repository_contract(&Database::open(folder.path()).unwrap());

    let folder = tempfile::tempdir().unwrap();
    let tokens = AgentTokens::new(
        Arc::new(Database::open(folder.path()).unwrap()),
        Arc::new(FixedClock::at(1_000_000)),
    );
    let (token, _) = tokens.create().unwrap();
    drop(tokens);
    for entry in std::fs::read_dir(folder.path()).unwrap() {
        let bytes = std::fs::read(entry.unwrap().path()).unwrap();
        assert!(
            !bytes.windows(64).any(|w| w == token.expose().as_bytes()),
            "the token is in a file of the data folder"
        );
    }
    let reopened = AgentTokens::new(
        Arc::new(Database::open(folder.path()).unwrap()),
        Arc::new(FixedClock::at(1_000_000)),
    );
    assert!(
        reopened.check(token.expose()).unwrap(),
        "the token survives a restart"
    );
}
