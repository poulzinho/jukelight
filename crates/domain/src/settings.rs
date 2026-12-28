use std::collections::BTreeMap;
use std::fmt;
use std::net::Ipv6Addr;
use std::time::Duration;

/// The longest setting in minutes: one day.
pub const MAX_MINUTES: u64 = 1440;
/// The most speakers you can name.
pub const MAX_SPEAKER_NAMES: usize = 50;
/// The longest name for a speaker, after trimming.
pub const MAX_NAME_CHARS: usize = 64;
/// BluOS's port, unless you say otherwise.
pub const DEFAULT_PLAYER_PORT: u16 = 11000;

const DEFAULT_GRACE: Duration = Duration::from_mins(10);
const DEFAULT_INPUT_LIMIT: Duration = Duration::from_mins(90);
/// The longest host name DNS allows.
const MAX_HOST_CHARS: usize = 253;

/// Jukelight's settings, as stored and changed in the admin app. Always
/// valid: the only way to a changed one is [`Settings::change`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    player: Option<PlayerAddress>,
    grace: Duration,
    input_limit: Duration,
    speaker_names: BTreeMap<String, String>,
    output_speaker: Option<String>,
}

/// Where the player answers.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PlayerAddress {
    host: String,
    port: u16,
}

/// A change of some settings; `None` leaves a setting as it is. For the
/// player and the output speaker, `Some(None)` clears them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SettingsChange {
    pub player: Option<Option<(String, u16)>>,
    pub grace_minutes: Option<u64>,
    pub input_limit_minutes: Option<u64>,
    pub speaker_names: Option<BTreeMap<String, String>>,
    /// A blank name clears it, like `Some(None)`.
    pub output_speaker: Option<Option<String>>,
}

/// Which setting a refusal is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingField {
    PlayerAddress,
    PlayerPort,
    Grace,
    InputLimit,
    SpeakerNames,
    OutputSpeaker,
}

/// One refused value: the setting and why. The reason never repeats a
/// value, so it may be logged: a speaker's name or an address is personal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefusedField {
    pub field: SettingField,
    pub reason: String,
}

/// A refused change: every refused value, in the order of the settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    fields: Vec<RefusedField>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            player: None,
            grace: DEFAULT_GRACE,
            input_limit: DEFAULT_INPUT_LIMIT,
            speaker_names: BTreeMap::new(),
            output_speaker: None,
        }
    }
}

impl Settings {
    pub fn player(&self) -> Option<&PlayerAddress> {
        self.player.as_ref()
    }

    /// How long the display stays on after playback stops.
    pub fn grace(&self) -> Duration {
        self.grace
    }

    /// How long an audio input counts as playing after its signal started.
    pub fn input_limit(&self) -> Duration {
        self.input_limit
    }

    /// From the name Music Assistant shows to your name for the speaker.
    pub fn speaker_names(&self) -> &BTreeMap<String, String> {
        &self.speaker_names
    }

    /// The speaker on the player's output.
    pub fn output_speaker(&self) -> Option<&str> {
        self.output_speaker.as_deref()
    }

    /// These settings with `change` applied, or every refused value. All or
    /// nothing: a refused change changes nothing.
    pub fn change(&self, change: SettingsChange) -> Result<Self, Refused> {
        let mut next = self.clone();
        let mut refused = Vec::new();

        if let Some(player) = change.player {
            match player.map(|(host, port)| PlayerAddress::new(&host, port)) {
                None => next.player = None,
                Some(Ok(address)) => next.player = Some(address),
                Some(Err(fields)) => refused.extend(fields.fields),
            }
        }
        if let Some(minutes) = change.grace_minutes {
            match self::minutes(SettingField::Grace, minutes) {
                Ok(grace) => next.grace = grace,
                Err(field) => refused.push(field),
            }
        }
        if let Some(minutes) = change.input_limit_minutes {
            match self::minutes(SettingField::InputLimit, minutes) {
                Ok(limit) => next.input_limit = limit,
                Err(field) => refused.push(field),
            }
        }
        if let Some(names) = change.speaker_names {
            match speaker_names(names) {
                Ok(names) => next.speaker_names = names,
                Err(field) => refused.push(field),
            }
        }
        if let Some(name) = change.output_speaker {
            match output_speaker(name) {
                Ok(name) => next.output_speaker = name,
                Err(field) => refused.push(field),
            }
        }

        if refused.is_empty() {
            Ok(next)
        } else {
            Err(Refused { fields: refused })
        }
    }
}

impl PlayerAddress {
    /// A host name (letters, digits, `.`, `-` and `_`: nothing a URL reads
    /// as a delimiter), an IPv4 address or an IPv6 address (with or without
    /// brackets), without a port, scheme, path or spaces; and a port from 1
    /// to 65535. Trims the host and keeps an IPv6 address without brackets.
    /// Refuses every invalid part.
    pub fn new(host: &str, port: u16) -> Result<Self, Refused> {
        let mut refused = Vec::new();
        let host = host.trim();
        let unbracketed = host
            .strip_prefix('[')
            .and_then(|host| host.strip_suffix(']'))
            .unwrap_or(host);
        let ipv6 = unbracketed.parse::<Ipv6Addr>().is_ok();
        if host.is_empty() {
            refused.push(refuse(SettingField::PlayerAddress, "required"));
        } else if !ipv6
            && (host.len() > MAX_HOST_CHARS
                || !host
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')))
        {
            refused.push(refuse(
                SettingField::PlayerAddress,
                "a host name or IP address, without a port, http:// or a path",
            ));
        }
        if port == 0 {
            refused.push(refuse(
                SettingField::PlayerPort,
                "expected a port number from 1 to 65535",
            ));
        }
        if !refused.is_empty() {
            return Err(Refused { fields: refused });
        }
        Ok(Self {
            host: if ipv6 { unbracketed } else { host }.to_owned(),
            port,
        })
    }

    /// The host name or IP address, an IPv6 address without brackets.
    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn port(&self) -> u16 {
        self.port
    }
}

impl Refused {
    pub fn fields(&self) -> &[RefusedField] {
        &self.fields
    }
}

impl SettingField {
    /// The setting's name in messages.
    pub fn label(self) -> &'static str {
        match self {
            Self::PlayerAddress => "player address",
            Self::PlayerPort => "player port",
            Self::Grace => "grace period",
            Self::InputLimit => "audio input limit",
            Self::SpeakerNames => "speaker names",
            Self::OutputSpeaker => "output speaker",
        }
    }
}

impl fmt::Display for RefusedField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.field.label(), self.reason)
    }
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, field) in self.fields.iter().enumerate() {
            if i > 0 {
                f.write_str("; ")?;
            }
            write!(f, "{field}")?;
        }
        Ok(())
    }
}

impl std::error::Error for Refused {}
impl std::error::Error for RefusedField {}

fn refuse(field: SettingField, reason: &str) -> RefusedField {
    RefusedField {
        field,
        reason: reason.to_owned(),
    }
}

fn minutes(field: SettingField, minutes: u64) -> Result<Duration, RefusedField> {
    if minutes <= MAX_MINUTES {
        Ok(Duration::from_secs(minutes * 60))
    } else {
        Err(refuse(
            field,
            &format!("expected whole minutes from 0 to {MAX_MINUTES}"),
        ))
    }
}

fn speaker_names(
    names: BTreeMap<String, String>,
) -> Result<BTreeMap<String, String>, RefusedField> {
    if names.len() > MAX_SPEAKER_NAMES {
        return Err(refuse(
            SettingField::SpeakerNames,
            &format!("at most {MAX_SPEAKER_NAMES}"),
        ));
    }
    // The reported name stays as reported: it is the key the speaker's
    // name is looked up by. Only your name is trimmed.
    names
        .into_iter()
        .map(|(reported, name)| {
            if reported.trim().is_empty() {
                return Err(refuse(
                    SettingField::SpeakerNames,
                    "a speaker's reported name is required",
                ));
            }
            let name = name.trim();
            if (1..=MAX_NAME_CHARS).contains(&name.chars().count()) {
                Ok((reported, name.to_owned()))
            } else {
                Err(refuse(
                    SettingField::SpeakerNames,
                    &format!("every name needs 1 to {MAX_NAME_CHARS} characters"),
                ))
            }
        })
        .collect()
}

fn output_speaker(name: Option<String>) -> Result<Option<String>, RefusedField> {
    let Some(name) = name.map(|name| name.trim().to_owned()) else {
        return Ok(None);
    };
    match name.chars().count() {
        0 => Ok(None),
        n if n > MAX_NAME_CHARS => Err(refuse(
            SettingField::OutputSpeaker,
            &format!("at most {MAX_NAME_CHARS} characters"),
        )),
        _ => Ok(Some(name)),
    }
}
