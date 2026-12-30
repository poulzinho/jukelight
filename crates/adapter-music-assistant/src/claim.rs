use jukelight_domain::{DeviceSnapshot, MusicAssistantAddress, Origin};
use reqwest::Url;

/// Decides from configuration alone whether Music Assistant drives a device:
/// the device plays a stream from Music Assistant's host whose path names
/// the device's player key. The port is not compared, because Music
/// Assistant's stream server port is configurable.
#[derive(Debug, Clone)]
pub struct ClaimRule {
    host: String,
}

impl ClaimRule {
    pub fn new(music_assistant: &MusicAssistantAddress) -> Self {
        Self {
            host: music_assistant.host().to_owned(),
        }
    }

    pub fn claims(&self, device: &DeviceSnapshot) -> bool {
        let Origin::Stream { url } = &device.origin else {
            return false;
        };
        let Ok(url) = Url::parse(url) else {
            return false;
        };
        !device.player_key.is_empty()
            && url.host_str().is_some_and(|host| {
                host.trim_start_matches('[')
                    .trim_end_matches(']')
                    .eq_ignore_ascii_case(&self.host)
            })
            && url
                .path_segments()
                .is_some_and(|mut segments| segments.any(|segment| segment == device.player_key))
    }
}
