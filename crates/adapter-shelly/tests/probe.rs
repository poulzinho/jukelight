//! Spec: plug, "Testing a plug", against a local server with the recorded
//! answers in `fixtures/`.

#![allow(clippy::unwrap_used, clippy::expect_used)] // tests may panic on bad test data

use std::path::PathBuf;
use std::time::Duration;

use axum::Router;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::get;
use jukelight_adapter_shelly::ShellyProbe;
use jukelight_application::{PlugProbe, PlugProbeError, ProbedPlug};
use jukelight_domain::PlugAddress;

fn fixture(name: &str) -> String {
    std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name),
    )
    .unwrap()
}

fn json(body: String) -> Response {
    ([(header::CONTENT_TYPE, "application/json")], body).into_response()
}

async fn probe_at(answer: fn() -> Response) -> Result<ProbedPlug, PlugProbeError> {
    let app = Router::new().route("/shelly", get(move || async move { answer() }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move { axum::serve(listener, app).await });
    ShellyProbe::with_port(port)
        .test(&PlugAddress::new("127.0.0.1").unwrap())
        .await
}

#[tokio::test]
async fn a_shelly_gen_3_with_authentication() {
    let result = probe_at(|| json(fixture("shelly-gen3.json"))).await;
    assert_eq!(
        result,
        Ok(ProbedPlug {
            generation: 3,
            model: "S3PL-30110EU".into(),
            authentication: true,
        })
    );
}

#[tokio::test]
async fn a_shelly_gen_1() {
    let result = probe_at(|| json(fixture("shelly-gen1.json"))).await;
    assert_eq!(result, Err(PlugProbeError::ShellyGen1));
}

#[tokio::test]
async fn something_else_answers() {
    let html = probe_at(|| {
        (
            [(header::CONTENT_TYPE, "text/html")],
            "<html><body>Example router</body></html>",
        )
            .into_response()
    })
    .await;
    assert_eq!(html, Err(PlugProbeError::NotAShelly));
    let other_json = probe_at(|| json(r#"{"name": "example"}"#.into())).await;
    assert_eq!(other_json, Err(PlugProbeError::NotAShelly));
    let missing = probe_at(|| StatusCode::NOT_FOUND.into_response()).await;
    assert_eq!(missing, Err(PlugProbeError::NotAShelly));
}

#[tokio::test]
async fn nothing_answers() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let result = ShellyProbe::with_port(port)
        .test(&PlugAddress::new("127.0.0.1").unwrap())
        .await;
    assert_eq!(result, Err(PlugProbeError::NoAnswer));
}

#[tokio::test]
async fn a_redirect_is_not_followed() {
    let result =
        probe_at(|| Redirect::temporary("http://192.168.1.99/shelly").into_response()).await;
    assert_eq!(result, Err(PlugProbeError::NotAShelly));
}

#[tokio::test]
async fn a_slow_answer_counts_as_none() {
    let app = Router::new().route(
        "/shelly",
        get(|| async {
            tokio::time::sleep(Duration::from_millis(800)).await;
            json(fixture("shelly-gen3.json"))
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move { axum::serve(listener, app).await });
    let result = ShellyProbe::with_port(port)
        .timeout(Duration::from_millis(200))
        .test(&PlugAddress::new("127.0.0.1").unwrap())
        .await;
    assert_eq!(result, Err(PlugProbeError::NoAnswer));
}

#[test]
fn the_timeout_is_5_seconds_and_the_port_80() {
    assert_eq!(ShellyProbe::TIMEOUT, Duration::from_secs(5));
    assert_eq!(
        ShellyProbe::new().url(&PlugAddress::new("192.168.1.60").unwrap()),
        "http://192.168.1.60:80/shelly"
    );
    assert_eq!(
        ShellyProbe::new().url(&PlugAddress::new("fd00::60").unwrap()),
        "http://[fd00::60]:80/shelly"
    );
}
