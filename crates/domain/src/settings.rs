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
    music_assistant: Option<MusicAssistantAddress>,
    plug: Option<Plug>,
}

/// Where the player answers.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PlayerAddress {
    host: String,
    port: u16,
}

/// Where Music Assistant answers: an `http` or `https` URL with a host,
/// without a user name, password, query or fragment, and without a trailing
/// slash. The scheme and host are lower case.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MusicAssistantAddress {
    url: String,
    host: String,
}

/// A change of some settings; `None` leaves a setting as it is. For the
/// player, the output speaker and Music Assistant, `Some(None)` clears them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SettingsChange {
    pub player: Option<Option<(String, u16)>>,
    pub grace_minutes: Option<u64>,
    pub input_limit_minutes: Option<u64>,
    pub speaker_names: Option<BTreeMap<String, String>>,
    /// A blank name clears it, like `Some(None)`.
    pub output_speaker: Option<Option<String>>,
    /// Music Assistant's address; changed only together with its token.
    pub music_assistant: Option<Option<String>>,
    /// The smart plug's kind and host; its password is a secret.
    pub plug: Option<Option<(PlugKind, String)>>,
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
    MusicAssistantAddress,
    PlugAddress,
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
            music_assistant: None,
            plug: None,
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

    /// Where Music Assistant answers, if it is connected.
    pub fn music_assistant(&self) -> Option<&MusicAssistantAddress> {
        self.music_assistant.as_ref()
    }

    /// The smart plug, if one is set.
    pub fn plug(&self) -> Option<&Plug> {
        self.plug.as_ref()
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
        if let Some(address) = change.music_assistant {
            match address.as_deref().map(MusicAssistantAddress::new) {
                None => next.music_assistant = None,
                Some(Ok(address)) => next.music_assistant = Some(address),
                Some(Err(fields)) => refused.extend(fields.fields),
            }
        }

        if let Some(plug) = change.plug {
            match plug
                .map(|(kind, host)| PlugAddress::new(&host).map(|address| Plug { kind, address }))
            {
                None => next.plug = None,
                Some(Ok(plug)) => next.plug = Some(plug),
                Some(Err(fields)) => refused.extend(fields.fields),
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
        let host = checked_host(SettingField::PlayerAddress, host)
            .map_err(|field| refused.push(field))
            .ok();
        if port == 0 {
            refused.push(refuse(
                SettingField::PlayerPort,
                "expected a port number from 1 to 65535",
            ));
        }
        match host {
            Some(host) if refused.is_empty() => Ok(Self { host, port }),
            _ => Err(Refused { fields: refused }),
        }
    }

    /// The host name or IP address, an IPv6 address without brackets.
    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn port(&self) -> u16 {
        self.port
    }
}

/// A host name (letters, digits, `.`, `-` and `_`), an IPv4 address or an
/// IPv6 address (with or without brackets), without a port, scheme, path
/// or spaces: trimmed, an IPv6 address without brackets. The reason never
/// repeats the value.
fn checked_host(field: SettingField, host: &str) -> Result<String, RefusedField> {
    let host = host.trim();
    let unbracketed = host
        .strip_prefix('[')
        .and_then(|host| host.strip_suffix(']'))
        .unwrap_or(host);
    if unbracketed.parse::<Ipv6Addr>().is_ok() {
        return Ok(unbracketed.to_owned());
    }
    if host.is_empty() {
        return Err(refuse(field, "required"));
    }
    if host.len() > MAX_HOST_CHARS
        || !host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
    {
        return Err(refuse(
            field,
            "a host name or IP address, without a port, http:// or a path",
        ));
    }
    Ok(host.to_owned())
}

/// The kinds of smart plug Jukelight knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlugKind {
    /// A Shelly of generation 2 or later (RPC API, digest authentication).
    ShellyGen2,
}

impl PlugKind {
    /// The stored and published name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ShellyGen2 => "shelly",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "shelly" => Some(Self::ShellyGen2),
            _ => None,
        }
    }
}

/// Where the plug answers: a host, with the player's rules, and no port.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PlugAddress {
    host: String,
}

impl PlugAddress {
    pub fn new(host: &str) -> Result<Self, Refused> {
        checked_host(SettingField::PlugAddress, host)
            .map(|host| Self { host })
            .map_err(|field| Refused {
                fields: vec![field],
            })
    }

    /// The host name or IP address, an IPv6 address without brackets.
    pub fn host(&self) -> &str {
        &self.host
    }
}

/// The smart plug that switches the monitor's power.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Plug {
    pub kind: PlugKind,
    pub address: PlugAddress,
}

impl MusicAssistantAddress {
    /// Checks and normalises `text` (trimmed, without a trailing slash).
    /// The reason never repeats the address: it may hold a password.
    pub fn new(text: &str) -> Result<Self, Refused> {
        let refused = || Refused {
            fields: vec![refuse(
                SettingField::MusicAssistantAddress,
                "an http:// or https:// address with a host, without a user name or password",
            )],
        };
        let text = text.trim();
        let (scheme, rest) = text.split_once("://").ok_or_else(refused)?;
        let scheme = scheme.to_ascii_lowercase();
        if !matches!(scheme.as_str(), "http" | "https")
            || rest.chars().any(|c| c.is_whitespace() || c.is_control())
            || rest.contains(['?', '#', '@', '\\'])
        {
            return Err(refused());
        }
        let (authority, path) = rest.find('/').map_or((rest, ""), |at| rest.split_at(at));
        let (host, port) = split_port(authority).ok_or_else(refused)?;
        let host = if let Some(inner) = host.strip_prefix('[') {
            let inner = inner.strip_suffix(']').ok_or_else(refused)?;
            // Canonical, as in the stream URLs the host is compared with.
            inner
                .parse::<Ipv6Addr>()
                .map_err(|_| refused())?
                .to_string()
        } else if !host.is_empty()
            && host.len() <= MAX_HOST_CHARS
            && host
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
            && numeric_host_is_ipv4(host)
        {
            host.to_ascii_lowercase()
        } else {
            return Err(refused());
        };
        let shown_host = if host.contains(':') {
            format!("[{host}]")
        } else {
            host.clone()
        };
        let port = port.map_or(String::new(), |port| format!(":{port}"));
        let path = path.trim_end_matches('/');
        Ok(Self {
            url: format!("{scheme}://{shown_host}{port}{path}"),
            host,
        })
    }

    /// The normalised URL, for example `http://192.168.1.50:8095`.
    pub fn as_str(&self) -> &str {
        &self.url
    }

    /// The host, lower case; an IPv6 address without brackets.
    pub fn host(&self) -> &str {
        &self.host
    }
}

/// URL parsers read a host whose last label is a number (all decimal
/// digits, or `0x` and hexadecimal digits) as an IPv4 address, in forms such
/// as `0xc0a80132` or `3232235826`. Such a host must be a dotted decimal
/// IPv4 address (without leading zeros, which some parsers read as octal),
/// so the stored host is the one the stream URLs show.
fn numeric_host_is_ipv4(host: &str) -> bool {
    let last = host.trim_end_matches('.').rsplit('.').next().unwrap_or("");
    let hexadecimal = last
        .strip_prefix("0x")
        .or_else(|| last.strip_prefix("0X"))
        .is_some_and(|digits| digits.chars().all(|c| c.is_ascii_hexdigit()));
    let decimal = last.chars().all(|c| c.is_ascii_digit());
    !(hexadecimal || decimal) || host.parse::<std::net::Ipv4Addr>().is_ok()
}

/// Splits `host[:port]` (the host may be a bracketed IPv6 address). `None`
/// when the port isn't a number from 1 to 65535.
fn split_port(authority: &str) -> Option<(&str, Option<u16>)> {
    let colon = if authority.starts_with('[') {
        let end = authority.find(']')?;
        match &authority[end + 1..] {
            "" => None,
            rest if rest.starts_with(':') => Some(end + 1),
            _ => return None,
        }
    } else {
        authority.rfind(':')
    };
    let Some(colon) = colon else {
        return Some((authority, None));
    };
    let port = authority[colon + 1..]
        .parse::<u16>()
        .ok()
        .filter(|&port| port != 0)?;
    Some((&authority[..colon], Some(port)))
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
            Self::MusicAssistantAddress => "Music Assistant address",
            Self::PlugAddress => "plug address",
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
