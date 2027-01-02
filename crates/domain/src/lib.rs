//! Jukelight's playback model, in its own language.
//!
//! What a player is doing (a snapshot), how its position moves, how good the
//! audio is, which events follow from one snapshot to the next, and when the
//! display should be on. No IO, no vendor terms: adapters translate into
//! these types.

mod changes;
mod display;
mod playback;
mod quality;
mod settings;
mod time;

pub use changes::{Changes, POSITION_TOLERANCE, PlayerEvent, detect_changes};
pub use display::{DEFAULT_INPUT_LIMIT, DisplayPolicy, DisplayPower};
pub use playback::{
    ArtworkRef, AudioInput, Brand, Content, DeviceSnapshot, InputKind, Origin, Output, OutputKind,
    Palette, PlaybackState, PlayerSnapshot, Position, QueueEntry, QueueView, Rgb, Route, Service,
    Session, Source, Speaker, SpeakerKind, Track,
};
pub use quality::{
    AudioFormat, AudioQuality, Change, Decibels, Delivery, QualityClass, QualityMeasure, is_pcm,
    signal_class,
};
pub use settings::{
    DEFAULT_PLAYER_PORT, MAX_MINUTES, MAX_NAME_CHARS, MAX_SPEAKER_NAMES, MusicAssistantAddress,
    PlayerAddress, Plug, PlugAddress, PlugKind, Refused, RefusedField, SettingField, Settings,
    SettingsChange,
};
pub use time::Timestamp;
