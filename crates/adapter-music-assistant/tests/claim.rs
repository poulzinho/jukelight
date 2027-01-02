//! Spec: session-music-assistant, "Claiming the session".

#![allow(clippy::unwrap_used, clippy::expect_used)] // tests may panic on bad test data

use jukelight_adapter_music_assistant::ClaimRule;
use jukelight_domain::{DeviceSnapshot, MusicAssistantAddress, Origin, PlaybackState};

const MA_URL: &str = "http://192.168.1.50:8095";
const FLOW_URL: &str = "http://192.168.1.50:8097/flow/session1/aabbccddeeff/00000000000000000000000000000001/aabbccddeeff.flac";

fn device(origin: Origin) -> DeviceSnapshot {
    DeviceSnapshot {
        maker: None,
        name: "Living Room".into(),
        player_key: "aabbccddeeff".into(),
        online: true,
        state: PlaybackState::Playing,
        origin,
        content: None,
        outputs: Vec::new(),
    }
}

fn stream(url: &str) -> Origin {
    Origin::Stream { url: url.into() }
}

#[test]
fn stream_from_music_assistant_for_this_player() {
    let rule = rule_for(MA_URL);
    assert!(rule.claims(&device(stream(FLOW_URL))));
}

#[test]
fn stream_for_another_player() {
    let rule = rule_for(MA_URL);
    let url = FLOW_URL.replace("aabbccddeeff", "112233445566");
    assert!(!rule.claims(&device(stream(&url))));
}

#[test]
fn stream_from_another_host() {
    let rule = rule_for(MA_URL);
    let url = "http://192.168.1.60:8097/flow/session1/aabbccddeeff/x.flac";
    assert!(!rule.claims(&device(stream(url))));
}

#[test]
fn service_session() {
    let rule = rule_for(MA_URL);
    let origin = Origin::Service {
        brand: None,
        id: "Qobuz".into(),
        name: "Qobuz".into(),
        cast: false,
    };
    assert!(!rule.claims(&device(origin)));
}

#[test]
fn host_names_compare_without_case() {
    let rule = rule_for("http://Music-Assistant.local:8095/");
    let url = "http://music-assistant.local:8097/flow/s/aabbccddeeff/x.flac";
    assert!(rule.claims(&device(stream(url))));
}

#[test]
fn player_key_must_be_a_whole_path_segment() {
    let rule = rule_for(MA_URL);
    let url = "http://192.168.1.50:8097/flow/s/xaabbccddeeff/x.flac";
    assert!(!rule.claims(&device(stream(url))));
}

#[test]
fn no_player_key_claims_nothing() {
    let rule = rule_for(MA_URL);
    let mut device = device(stream("http://192.168.1.50:8097/flow//x.flac"));
    device.player_key = String::new();
    assert!(!rule.claims(&device));
}

/// The address itself is checked by the domain (`MusicAssistantAddress`);
/// a rule exists only for a valid one.
fn rule_for(address: &str) -> ClaimRule {
    ClaimRule::new(&MusicAssistantAddress::new(address).unwrap())
}

#[test]
fn ipv6_host_is_claimed() {
    let rule = rule_for("http://[fd00::50]:8095");
    let device = device(stream(
        "http://[fd00::50]:8097/flow/session1/aabbccddeeff/1/aabbccddeeff.flac",
    ));
    assert!(rule.claims(&device));
}

/// Found in review (#70): an address typed in a non-canonical form still
/// matches its own streams.
#[test]
fn a_non_canonical_ipv6_address_is_claimed() {
    let rule = rule_for("http://[FD00:0:0:0:0:0:0:50]:8095");
    let device = device(stream(
        "http://[fd00::50]:8097/flow/session1/aabbccddeeff/1/aabbccddeeff.flac",
    ));
    assert!(rule.claims(&device));
}
