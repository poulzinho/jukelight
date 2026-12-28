//! Spec: device-bluos, "Finding players" (from parsed announcements) and
//! "Testing an address" (against a local server with recorded answers).

#![allow(clippy::unwrap_used, clippy::expect_used)] // tests may panic on bad test data

use std::net::Ipv4Addr;
use std::path::PathBuf;

use axum::Router;
use axum::routing::get;
use jukelight_adapter_bluos::{Announcement, BluosProbe, players_from};
use jukelight_application::{FoundPlayer, PlayerProbe, ProbeError};
use jukelight_domain::PlayerAddress;

fn announcement(fullname: &str, addresses: &[Ipv4Addr], port: u16) -> Announcement {
    Announcement {
        fullname: fullname.into(),
        addresses: addresses.to_vec(),
        port,
    }
}

#[test]
fn two_players_announce_themselves() {
    let found = players_from(vec![
        announcement(
            "Example Player._musc._tcp.local.",
            &[Ipv4Addr::new(192, 168, 1, 40)],
            11000,
        ),
        announcement(
            "Example Kitchen Player._musc._tcp.local.",
            &[Ipv4Addr::new(192, 168, 1, 41)],
            11000,
        ),
    ]);
    assert_eq!(
        found,
        [
            FoundPlayer {
                name: "Example Kitchen Player".into(),
                host: "192.168.1.41".into(),
                port: 11000,
            },
            FoundPlayer {
                name: "Example Player".into(),
                host: "192.168.1.40".into(),
                port: 11000,
            },
        ]
    );
}

#[test]
fn nothing_announced() {
    assert_eq!(players_from(Vec::new()), []);
}

#[test]
fn other_services() {
    let found = players_from(vec![
        announcement(
            "Example Printer._ipp._tcp.local.",
            &[Ipv4Addr::new(192, 168, 1, 60)],
            631,
        ),
        announcement(
            "Example Music Assistant._mass._tcp.local.",
            &[Ipv4Addr::new(192, 168, 1, 50)],
            8095,
        ),
    ]);
    assert_eq!(found, []);
}

#[test]
fn announced_twice_and_on_several_addresses() {
    let found = players_from(vec![
        announcement(
            "Example Player._musc._tcp.local.",
            &[
                Ipv4Addr::new(192, 168, 1, 40),
                Ipv4Addr::new(192, 168, 1, 39),
            ],
            11000,
        ),
        announcement(
            "Example Player._musc._tcp.local.",
            &[Ipv4Addr::new(192, 168, 1, 40)],
            11000,
        ),
    ]);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].host, "192.168.1.39");
}

#[test]
fn no_ipv4_address() {
    let found = players_from(vec![announcement(
        "Example Player._musc._tcp.local.",
        &[],
        11000,
    )]);
    assert_eq!(found, []);
}

fn sync_status() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/qobuz-native-playing/syncstatus.xml");
    std::fs::read_to_string(path)
        .unwrap()
        .replace("modelName=\"NODE\"", "modelName=\"Example Model\"")
}

async fn serve(app: Router) -> u16 {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    port
}

fn local(port: u16) -> PlayerAddress {
    PlayerAddress::new("127.0.0.1", port).unwrap()
}

#[tokio::test]
async fn a_player_answers() {
    let body = sync_status();
    let port = serve(Router::new().route("/SyncStatus", get(move || async move { body }))).await;
    let probed = BluosProbe::new().probe(&local(port)).await.unwrap();
    assert_eq!(probed.name, "Example Player");
    assert_eq!(probed.model.as_deref(), Some("Example Model"));
}

#[tokio::test]
async fn nothing_answers() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let error = BluosProbe::new().probe(&local(port)).await.unwrap_err();
    assert_eq!(error, ProbeError::NoAnswer);
}

#[tokio::test]
async fn something_else_answers() {
    let port = serve(Router::new().fallback(get(|| async {
        axum::response::Html("<html><body>Example router</body></html>")
    })))
    .await;
    let error = BluosProbe::new().probe(&local(port)).await.unwrap_err();
    assert_eq!(error, ProbeError::NotAPlayer);
}

#[tokio::test]
async fn an_error_page() {
    let port = serve(Router::new()).await;
    let error = BluosProbe::new().probe(&local(port)).await.unwrap_err();
    assert_eq!(error, ProbeError::NotAPlayer);
}

/// Found in review (#65): any XML with a name and a MAC address passed.
#[tokio::test]
async fn other_xml_with_a_name_answers() {
    let port = serve(Router::new().route(
        "/SyncStatus",
        get(|| async { r#"<other name="Example Player" mac="aa:bb:cc:dd:ee:ff"/>"# }),
    ))
    .await;
    let error = BluosProbe::new().probe(&local(port)).await.unwrap_err();
    assert_eq!(error, ProbeError::NotAPlayer);
}

/// Found in review (#65): the test followed a redirect to another endpoint
/// and reported its answer.
#[tokio::test]
async fn a_redirect_is_not_followed() {
    let body = sync_status();
    let port = serve(
        Router::new()
            .route(
                "/SyncStatus",
                get(|| async { axum::response::Redirect::temporary("/elsewhere") }),
            )
            .route("/elsewhere", get(move || async move { body })),
    )
    .await;
    let error = BluosProbe::new().probe(&local(port)).await.unwrap_err();
    assert_eq!(error, ProbeError::NotAPlayer);
}

/// Found in review (#65): the lowest address was paired with the port of
/// another announcement.
#[test]
fn each_address_keeps_its_own_port() {
    let found = players_from(vec![
        announcement(
            "Example Player._musc._tcp.local.",
            &[Ipv4Addr::new(192, 168, 1, 40)],
            11000,
        ),
        announcement(
            "Example Player._musc._tcp.local.",
            &[Ipv4Addr::new(192, 168, 1, 39)],
            11001,
        ),
    ]);
    assert_eq!(found.len(), 1);
    assert_eq!(
        (found[0].host.as_str(), found[0].port),
        ("192.168.1.39", 11001)
    );
}
