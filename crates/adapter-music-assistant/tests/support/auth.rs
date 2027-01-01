//! A fake Music Assistant for logging in and testing a connection: it
//! serves the recorded answers in `fixtures/auth/` and records what it gets.

#![allow(dead_code, clippy::unwrap_used, clippy::expect_used)] // shared by several test binaries

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Json;
use axum::Router;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use jukelight_domain::MusicAssistantAddress;
use serde_json::Value;

pub const USERNAME: &str = "jukelight";
pub const PASSWORD: &str = "example-password-0123456789";
pub const SESSION_TOKEN: &str = "example-session-token-0123456789";
pub const LONG_LIVED_TOKEN: &str = "example-long-lived-token-0123456789";

/// How the fake behaves.
#[derive(Clone, Default)]
pub struct Behaviour {
    /// Refuses to create a token, as for a user without the right.
    pub refuse_token_creation: bool,
    /// Answers `/info` and everything else like a plain web server.
    pub not_music_assistant: bool,
    /// Waits this long before every answer.
    pub delay: Option<Duration>,
    /// Redirects every request to this address.
    pub redirect_to: Option<String>,
    /// Sends the headers of an answer at once, then a body that never ends.
    pub stall_body: bool,
}

/// One request: the path, the bearer token and the JSON body.
pub type Request = (String, Option<String>, Value);

#[derive(Clone, Default)]
struct Shared {
    behaviour: Behaviour,
    /// Each request: the path, the bearer token and the JSON body.
    requests: Arc<Mutex<Vec<Request>>>,
}

pub struct AuthServer {
    shared: Shared,
    pub address: MusicAssistantAddress,
}

fn fixture(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/auth")
        .join(name);
    std::fs::read_to_string(path).unwrap()
}

fn json(status: StatusCode, name: &str) -> Response {
    (
        status,
        [(header::CONTENT_TYPE, "application/json")],
        fixture(name),
    )
        .into_response()
}

fn bearer(headers: &HeaderMap) -> Option<String> {
    headers
        .get(header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
        .map(str::to_owned)
}

async fn prelude(shared: &Shared) -> Option<Response> {
    if let Some(delay) = shared.behaviour.delay {
        tokio::time::sleep(delay).await;
    }
    if shared.behaviour.stall_body {
        let never = futures::stream::pending::<Result<axum::body::Bytes, std::io::Error>>();
        return Some(
            (
                StatusCode::OK,
                [(header::CONTENT_TYPE, "application/json")],
                axum::body::Body::from_stream(never),
            )
                .into_response(),
        );
    }
    if let Some(to) = &shared.behaviour.redirect_to {
        return Some((StatusCode::FOUND, [(header::LOCATION, to.clone())]).into_response());
    }
    if shared.behaviour.not_music_assistant {
        return Some(
            (
                StatusCode::OK,
                [(header::CONTENT_TYPE, "text/html")],
                "<html><body>Example router</body></html>",
            )
                .into_response(),
        );
    }
    None
}

async fn info(State(shared): State<Shared>, headers: HeaderMap) -> Response {
    shared
        .requests
        .lock()
        .unwrap()
        .push(("/info".into(), bearer(&headers), Value::Null));
    if let Some(early) = prelude(&shared).await {
        return early;
    }
    json(StatusCode::OK, "info.json")
}

async fn login(State(shared): State<Shared>, headers: HeaderMap, body: Json<Value>) -> Response {
    shared
        .requests
        .lock()
        .unwrap()
        .push(("/auth/login".into(), bearer(&headers), body.0.clone()));
    if let Some(early) = prelude(&shared).await {
        return early;
    }
    let credentials = &body.0["credentials"];
    if credentials["username"] == USERNAME && credentials["password"] == PASSWORD {
        json(StatusCode::OK, "login-accepted.json")
    } else {
        json(StatusCode::UNAUTHORIZED, "login-refused.json")
    }
}

async fn api(State(shared): State<Shared>, headers: HeaderMap, body: Json<Value>) -> Response {
    let token = bearer(&headers);
    shared
        .requests
        .lock()
        .unwrap()
        .push(("/api".into(), token.clone(), body.0.clone()));
    if let Some(early) = prelude(&shared).await {
        return early;
    }
    let unauthorized = || (StatusCode::UNAUTHORIZED, fixture("unauthorized.txt")).into_response();
    match body.0["command"].as_str() {
        Some("auth/token/create") if token.as_deref() == Some(SESSION_TOKEN) => {
            if shared.behaviour.refuse_token_creation {
                (StatusCode::FORBIDDEN, "Insufficient permissions").into_response()
            } else {
                json(StatusCode::OK, "token-create.json")
            }
        }
        Some("providers") if token.as_deref() == Some(LONG_LIVED_TOKEN) => {
            json(StatusCode::OK, "providers.json")
        }
        _ => unauthorized(),
    }
}

impl AuthServer {
    pub async fn start(behaviour: Behaviour) -> Self {
        let shared = Shared {
            behaviour,
            requests: Arc::default(),
        };
        let app = Router::new()
            .route("/info", get(info))
            .route("/auth/login", post(login))
            .route("/api", post(api))
            .with_state(shared.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move { axum::serve(listener, app).await });
        Self {
            shared,
            address: MusicAssistantAddress::new(&format!("http://127.0.0.1:{port}")).unwrap(),
        }
    }

    /// Each request: the path, the bearer token and the JSON body.
    pub fn requests(&self) -> Vec<Request> {
        self.shared.requests.lock().unwrap().clone()
    }
}

/// An address where nothing listens.
pub async fn nothing_listening() -> MusicAssistantAddress {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    MusicAssistantAddress::new(&format!("http://127.0.0.1:{port}")).unwrap()
}
