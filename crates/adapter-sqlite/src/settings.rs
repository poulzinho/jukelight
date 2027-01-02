use std::collections::BTreeMap;

use jukelight_application::{SettingsRepository, StorageError};
use jukelight_domain::{PlugKind, Settings, SettingsChange};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::{Database, storage};

/// The version of the stored document's shape. Version 2 added
/// `musicAssistant`, version 3 `plug`; older documents still load, without
/// them.
const DOCUMENT_VERSION: u32 = 3;
const BEFORE_MUSIC_ASSISTANT: u32 = 1;
const BEFORE_PLUG: u32 = 2;

/// The stored shape of the settings. Loading checks it through the domain,
/// so a damaged document is an error, never invalid settings.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Document {
    player: Option<Player>,
    grace_minutes: u64,
    input_limit_minutes: u64,
    speaker_names: BTreeMap<String, String>,
    output_speaker: Option<String>,
    /// Missing in version 1.
    #[serde(default)]
    music_assistant: Option<String>,
    /// Missing before version 3.
    #[serde(default)]
    plug: Option<StoredPlug>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredPlug {
    kind: String,
    host: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Player {
    host: String,
    port: u16,
}

impl SettingsRepository for Database {
    fn load(&self) -> Result<Option<Settings>, StorageError> {
        let row: Option<(u32, String)> = self
            .connection()
            .query_row(
                "SELECT version, document FROM settings WHERE id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(storage)?;
        let Some((version, document)) = row else {
            return Ok(None);
        };
        if ![DOCUMENT_VERSION, BEFORE_PLUG, BEFORE_MUSIC_ASSISTANT].contains(&version) {
            return Err(StorageError(format!(
                "the stored settings have version {version}; this Jukelight reads version {DOCUMENT_VERSION}"
            )));
        }
        let document: Document = serde_json::from_str(&document)
            .map_err(|error| StorageError(format!("the stored settings are damaged: {error}")))?;
        Settings::default()
            .change(SettingsChange {
                player: Some(document.player.map(|player| (player.host, player.port))),
                grace_minutes: Some(document.grace_minutes),
                input_limit_minutes: Some(document.input_limit_minutes),
                speaker_names: Some(document.speaker_names),
                output_speaker: Some(document.output_speaker),
                music_assistant: Some(document.music_assistant),
                plug: Some(
                    document
                        .plug
                        .map(|plug| {
                            PlugKind::from_name(&plug.kind)
                                .map(|kind| (kind, plug.host))
                                .ok_or_else(|| {
                                    StorageError(
                                        "the stored settings are damaged: unknown plug kind".into(),
                                    )
                                })
                        })
                        .transpose()?,
                ),
            })
            .map(Some)
            // The reasons name no value, so the error may be logged.
            .map_err(|refused| StorageError(format!("the stored settings are invalid: {refused}")))
    }

    fn save(&self, settings: &Settings) -> Result<(), StorageError> {
        write_settings(&self.connection(), settings)
    }

    fn stored_before_music_assistant(&self) -> Result<bool, StorageError> {
        let version: Option<u32> = self
            .connection()
            .query_row("SELECT version FROM settings WHERE id = 1", [], |row| {
                row.get(0)
            })
            .optional()
            .map_err(storage)?;
        Ok(version == Some(BEFORE_MUSIC_ASSISTANT))
    }
}

/// Writes the settings document, on its own or inside a transaction.
pub(crate) fn write_settings(
    connection: &rusqlite::Connection,
    settings: &Settings,
) -> Result<(), StorageError> {
    let document = Document {
        player: settings.player().map(|player| Player {
            host: player.host().to_owned(),
            port: player.port(),
        }),
        grace_minutes: settings.grace().as_secs() / 60,
        input_limit_minutes: settings.input_limit().as_secs() / 60,
        speaker_names: settings.speaker_names().clone(),
        output_speaker: settings.output_speaker().map(str::to_owned),
        music_assistant: settings
            .music_assistant()
            .map(|address| address.as_str().to_owned()),
        plug: settings.plug().map(|plug| StoredPlug {
            kind: plug.kind.as_str().to_owned(),
            host: plug.address.host().to_owned(),
        }),
    };
    let json = serde_json::to_string(&document).map_err(storage)?;
    connection
            .execute(
                "INSERT INTO settings (id, version, document) VALUES (1, ?1, ?2) \
                 ON CONFLICT (id) DO UPDATE SET version = excluded.version, document = excluded.document",
                params![DOCUMENT_VERSION, json],
            )
            .map_err(storage)?;
    Ok(())
}
