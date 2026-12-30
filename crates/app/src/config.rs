//! Configuration from environment variables. Two kinds:
//!
//! - Start-up settings (`HTTP_PORT`, `LOG_LEVEL`, `DATA_DIR`,
//!   `BRAND_ASSETS_DIR`, `JUKELIGHT_DEVICE`, `MA_URL`, `MA_TOKEN`): read at
//!   every start. An invalid one stops the process, with a message naming
//!   the variable.
//! - The seed (`BLUOS_HOST`, `BLUOS_PORT`, `DISPLAY_GRACE_MINUTES`,
//!   `INPUT_DISPLAY_MINUTES`, `SPEAKER_NAMES`, `PLAYER_OUTPUT_NAME`): imported
//!   into the stored settings on the first start only, then changed in the
//!   admin app. An invalid value is skipped with a warning, so an old `.env`
//!   never stops the upgrade.

use std::collections::BTreeMap;
use std::path::PathBuf;

use jukelight_adapter_fake::SCENARIOS;
use jukelight_adapter_sqlite::SecretKey;
use jukelight_application::Secret;
use jukelight_domain::{
    DEFAULT_PLAYER_PORT, MAX_MINUTES, MusicAssistantAddress, Settings, SettingsChange,
};

const LOG_LEVELS: [&str; 5] = ["trace", "debug", "info", "warn", "error"];
/// Where the container finds the user's logos (`./brand-assets`, mounted).
const DEFAULT_BRAND_ASSETS: &str = "/brand-assets";
/// Where the container keeps its database (the `jukelight-data` volume).
const DEFAULT_DATA_DIR: &str = "/data";

/// The seed variables, each with the setting the admin app now changes.
pub const SEED_VARIABLES: [(&str, &str); 8] = [
    ("BLUOS_HOST", "the player"),
    ("BLUOS_PORT", "the player"),
    ("DISPLAY_GRACE_MINUTES", "the grace period"),
    ("INPUT_DISPLAY_MINUTES", "the audio input limit"),
    ("SPEAKER_NAMES", "the speaker names"),
    ("PLAYER_OUTPUT_NAME", "the output speaker"),
    ("MA_URL", "Music Assistant"),
    ("MA_TOKEN", "Music Assistant"),
];

/// The variables imported only together, also into settings stored by a
/// version without the stored Music Assistant connection.
pub const MUSIC_ASSISTANT_VARIABLES: [&str; 2] = ["MA_URL", "MA_TOKEN"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// `JUKELIGHT_DEVICE=fake:<scenario>`: a scripted player instead of the
    /// stored one, which stays unchanged.
    pub fake_device: Option<String>,
    pub http_port: u16,
    pub log_level: String,
    /// The folder with the database (`DATA_DIR`).
    pub data_dir: PathBuf,
    /// `JUKELIGHT_SECRET_KEY`; without it, the key file in the data folder.
    pub secret_key: Option<SecretKey>,
    /// The folder with the user's brand logos; without it, no logos.
    pub brand_assets: PathBuf,
    /// The settings to store on the first start.
    pub seed: Seed,
}

/// The settings found in the environment, for the first start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seed {
    pub settings: Settings,
    /// Values skipped as invalid, by variable name; never a value itself.
    pub warnings: Vec<String>,
    /// The seed variables that are set, to say they're ignored later.
    pub set: Vec<&'static str>,
    /// `MA_URL` and `MA_TOKEN`, when both are set and valid. The token is
    /// stored encrypted at the import, never as a setting.
    pub music_assistant: Option<(MusicAssistantAddress, Secret)>,
    /// Why `MA_URL` and `MA_TOKEN` can't be imported, by name only.
    pub music_assistant_warning: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    /// For values that must never be printed, such as a key.
    #[error("{key} is invalid: {reason}")]
    Unusable {
        key: &'static str,
        reason: &'static str,
    },
    #[error("{key}={value:?} is invalid: {reason}")]
    Invalid {
        key: &'static str,
        value: String,
        reason: String,
    },
}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    /// Reads the configuration through `lookup`; empty values count as unset.
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let get = |key: &str| lookup(key).filter(|value| !value.trim().is_empty());

        let fake_device = match get("JUKELIGHT_DEVICE") {
            Some(value) => match value.strip_prefix("fake:") {
                Some(scenario) if SCENARIOS.contains(&scenario) => Some(scenario.to_owned()),
                Some(_) => {
                    return Err(invalid(
                        "JUKELIGHT_DEVICE",
                        &value,
                        format!("unknown scenario; choose fake:<{}>", SCENARIOS.join("|")),
                    ));
                }
                None => {
                    return Err(invalid(
                        "JUKELIGHT_DEVICE",
                        &value,
                        "use fake:<scenario>".into(),
                    ));
                }
            },
            None => None,
        };

        let log_level = get("LOG_LEVEL")
            .unwrap_or_else(|| "info".into())
            .to_lowercase();
        if !LOG_LEVELS.contains(&log_level.as_str()) {
            return Err(invalid(
                "LOG_LEVEL",
                &log_level,
                format!("choose one of {}", LOG_LEVELS.join(", ")),
            ));
        }

        Ok(Self {
            fake_device,
            http_port: port("HTTP_PORT", get("HTTP_PORT"), 8080)?,
            log_level,
            data_dir: PathBuf::from(get("DATA_DIR").unwrap_or_else(|| DEFAULT_DATA_DIR.into())),
            secret_key: get("JUKELIGHT_SECRET_KEY")
                .map(|value| secret_key(&value))
                .transpose()?,
            brand_assets: PathBuf::from(
                get("BRAND_ASSETS_DIR").unwrap_or_else(|| DEFAULT_BRAND_ASSETS.into()),
            ),
            seed: Seed::from_lookup(get),
        })
    }
}

impl Seed {
    /// Each seed variable on its own, so one invalid value skips only
    /// itself.
    fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Self {
        let mut seed = Self {
            settings: Settings::default(),
            warnings: Vec::new(),
            set: SEED_VARIABLES
                .iter()
                .map(|(key, _)| *key)
                .filter(|key| get(key).is_some())
                .collect(),
            music_assistant: None,
            music_assistant_warning: None,
        };

        // Checked on its own, so an invalid port warns even without a host.
        let port = match get("BLUOS_PORT") {
            None => DEFAULT_PLAYER_PORT,
            Some(value) => match value.trim().parse::<u16>() {
                Ok(port) if port > 0 => port,
                _ => {
                    seed.warnings.push(format!(
                        "BLUOS_PORT is not a port number from 1 to 65535; port {DEFAULT_PLAYER_PORT} is used"
                    ));
                    DEFAULT_PLAYER_PORT
                }
            },
        };
        if let Some(host) = get("BLUOS_HOST") {
            seed.apply(
                "BLUOS_HOST",
                "no player is set",
                SettingsChange {
                    player: Some(Some((host, port))),
                    ..SettingsChange::default()
                },
            );
        }
        if let Some(value) = get("DISPLAY_GRACE_MINUTES") {
            seed.minutes("DISPLAY_GRACE_MINUTES", &value, |minutes| SettingsChange {
                grace_minutes: Some(minutes),
                ..SettingsChange::default()
            });
        }
        if let Some(value) = get("INPUT_DISPLAY_MINUTES") {
            seed.minutes("INPUT_DISPLAY_MINUTES", &value, |minutes| SettingsChange {
                input_limit_minutes: Some(minutes),
                ..SettingsChange::default()
            });
        }
        if let Some(value) = get("SPEAKER_NAMES") {
            match speaker_names(&value) {
                Ok(names) => seed.apply(
                    "SPEAKER_NAMES",
                    "the reported names are shown",
                    SettingsChange {
                        speaker_names: Some(names),
                        ..SettingsChange::default()
                    },
                ),
                Err(error) => seed.warnings.push(format!(
                    "SPEAKER_NAMES is not a JSON object of names ({error}); the reported names are shown"
                )),
            }
        }
        match (get("MA_URL"), get("MA_TOKEN")) {
            (None, None) => {}
            (Some(url), Some(token)) if MusicAssistantAddress::new(&url).is_ok() => {
                seed.music_assistant = MusicAssistantAddress::new(&url)
                    .ok()
                    .map(|address| (address, Secret::new(token.trim())));
            }
            _ => {
                seed.music_assistant_warning = Some(
                    "MA_URL and MA_TOKEN are not imported: set both, with MA_URL an http:// or https:// address; or connect Music Assistant in the admin app".into(),
                );
            }
        }
        if let Some(name) = get("PLAYER_OUTPUT_NAME") {
            seed.apply(
                "PLAYER_OUTPUT_NAME",
                "no output speaker is set",
                SettingsChange {
                    output_speaker: Some(Some(name)),
                    ..SettingsChange::default()
                },
            );
        }
        seed
    }

    fn minutes(&mut self, key: &'static str, value: &str, change: impl Fn(u64) -> SettingsChange) {
        match value.trim().parse::<u64>() {
            Ok(minutes) => self.apply(key, "the default is used", change(minutes)),
            Err(_) => self.warnings.push(format!(
                "{key} is not whole minutes from 0 to {MAX_MINUTES}; the default is used"
            )),
        }
    }

    /// Applies one variable's change, or warns by its name and the reason,
    /// with what happens instead.
    fn apply(&mut self, key: &'static str, instead: &str, change: SettingsChange) {
        match self.settings.change(change) {
            Ok(settings) => self.settings = settings,
            Err(refused) => self.warnings.push(format!("{key}: {refused}; {instead}")),
        }
    }
}

/// `SPEAKER_NAMES`: a JSON object of names. An invalid value only warns, so
/// a typo never stops the kiosk; the error names no value from it.
fn speaker_names(value: &str) -> Result<BTreeMap<String, String>, String> {
    serde_json::from_str::<BTreeMap<String, String>>(value)
        .map_err(|error| format!("line {}, column {}", error.line(), error.column()))
}

/// 32 bytes in standard base64. The error never holds the value.
fn secret_key(value: &str) -> Result<SecretKey, ConfigError> {
    use base64::Engine as _;
    let unusable = || ConfigError::Unusable {
        key: "JUKELIGHT_SECRET_KEY",
        reason: "expected 32 bytes in base64 (for example from `openssl rand -base64 32`)",
    };
    let bytes = zeroize::Zeroizing::new(
        base64::engine::general_purpose::STANDARD
            .decode(value.trim())
            .map_err(|_| unusable())?,
    );
    let bytes: [u8; 32] = bytes.as_slice().try_into().map_err(|_| unusable())?;
    Ok(SecretKey::from_bytes(bytes))
}

fn port(key: &'static str, value: Option<String>, default: u16) -> Result<u16, ConfigError> {
    let Some(value) = value else {
        return Ok(default);
    };
    match value.trim().parse::<u16>() {
        Ok(port) if port > 0 => Ok(port),
        _ => Err(invalid(
            key,
            &value,
            "expected a port number from 1 to 65535".into(),
        )),
    }
}

fn invalid(key: &'static str, value: &str, reason: String) -> ConfigError {
    ConfigError::Invalid {
        key,
        value: value.to_owned(),
        reason,
    }
}
