//! Spec: plug, "The agent token" (the log says it changed, never the
//! token). A test binary of its own: the log capture uses a thread-local
//! subscriber, and `tracing` caches across threads whether a line is wanted.

#![allow(clippy::unwrap_used, clippy::expect_used)] // tests may panic on bad test data

use std::io::Write;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Body;
use axum::extract::connect_info::MockConnectInfo;
use axum::http::{Request, header};
use futures::FutureExt;
use futures::future::BoxFuture;
use http_body_util::BodyExt;
use jukelight_adapter_http::{AdminApi, admin_router};
use jukelight_application::testing::{
    FakeMusicAssistant, FixedClock, InMemoryAdmin, InMemoryAgentToken, InMemorySecrets,
    InMemorySettings, InMemorySettingsWithSecret,
};
use jukelight_application::{
    AdminService, AgentTokens, FoundPlayer, FoundServer, MusicAssistantConnection,
    MusicAssistantDiscovery, PlayerDiscovery, PlayerProbe, PlugProbe, PlugProbeError, PlugSettings,
    ProbeError, ProbedPlayer, ProbedPlug, SecretStore, SettingsService,
};
use jukelight_domain::{PlayerAddress, PlugAddress, Settings};
use serde_json::{Value, json};
use tower::ServiceExt;

struct Nothing;

impl PlayerDiscovery for Nothing {
    fn discover(&self, _wait: Duration) -> BoxFuture<'static, Vec<FoundPlayer>> {
        async { Vec::new() }.boxed()
    }
}
impl PlayerProbe for Nothing {
    fn probe(
        &self,
        _address: &PlayerAddress,
    ) -> BoxFuture<'static, Result<ProbedPlayer, ProbeError>> {
        async { Err(ProbeError::NoAnswer) }.boxed()
    }
}
impl MusicAssistantDiscovery for Nothing {
    fn discover(&self, _wait: Duration) -> BoxFuture<'static, Vec<FoundServer>> {
        async { Vec::new() }.boxed()
    }
}
impl PlugProbe for Nothing {
    fn test(
        &self,
        _address: &PlugAddress,
    ) -> BoxFuture<'static, Result<ProbedPlug, PlugProbeError>> {
        async { Err(PlugProbeError::NoAnswer) }.boxed()
    }
}

#[derive(Clone, Default)]
struct Logs(Arc<Mutex<Vec<u8>>>);

impl Write for Logs {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The admin API with fakes around it.
fn api() -> axum::Router {
    let repository = Arc::new(InMemorySettings::default());
    let settings = Arc::new(
        SettingsService::open(Arc::clone(&repository) as _, Settings::default)
            .unwrap()
            .service,
    );
    let secrets = Arc::new(InMemorySecrets::default());
    let store = Arc::new(InMemorySettingsWithSecret::new(
        repository,
        Arc::clone(&secrets),
    ));
    let admin = Arc::new(AdminService::new(
        Arc::new(InMemoryAdmin::default()),
        settings.subscribe(),
        false,
        Arc::new(FixedClock::at(1_000_000)),
    ));
    let music_assistant = Arc::new(FakeMusicAssistant::default());
    admin_router(AdminApi {
        admin: Arc::clone(&admin),
        settings: Arc::clone(&settings),
        discovery: Arc::new(Nothing),
        probe: Arc::new(Nothing),
        addresses: Vec::new(),
        discovery_wait: Duration::ZERO,
        music_assistant: Arc::new(
            MusicAssistantConnection::new(
                Arc::clone(&settings),
                Arc::clone(&secrets) as Arc<dyn SecretStore>,
                Arc::clone(&store) as _,
            )
            .unwrap(),
        ),
        music_assistant_login: Arc::clone(&music_assistant) as _,
        music_assistant_probe: music_assistant as _,
        music_assistant_discovery: Arc::new(Nothing),
        plug: Arc::new(PlugSettings::new(
            settings,
            secrets as Arc<dyn SecretStore>,
            store,
        )),
        agent_tokens: Arc::new(AgentTokens::new(
            Arc::new(InMemoryAgentToken::default()),
            Arc::new(FixedClock::at(1_000_000)),
        )),
        plug_probe: Arc::new(Nothing),
    })
}

#[tokio::test(flavor = "current_thread")]
async fn creating_the_agent_token_logs_that_it_changed_without_it() {
    let logs = Logs::default();
    let writer = logs.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);

    let api = api();
    let kiosk: SocketAddr = "127.0.0.1:50000".parse().unwrap();
    let call = |request: Request<Body>| {
        let api = api.clone();
        async move {
            let response = api
                .layer(MockConnectInfo(kiosk))
                .oneshot(request)
                .await
                .unwrap();
            let cookie = response
                .headers()
                .get(header::SET_COOKIE)
                .map(|v| v.to_str().unwrap().to_owned());
            let bytes = response.into_body().collect().await.unwrap().to_bytes();
            (
                cookie,
                serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null),
            )
        }
    };
    let code = call(
        Request::get("/api/v1/setup")
            .header(header::HOST, "localhost:8080")
            .body(Body::empty())
            .unwrap(),
    )
    .await
    .1["code"]
        .as_str()
        .unwrap()
        .to_owned();
    let (cookie, _) = call(
        Request::post("/api/v1/admin/setup")
            .header(header::HOST, "localhost:8080")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({"username": "admin", "password": "example-password", "code": code})
                    .to_string(),
            ))
            .unwrap(),
    )
    .await;
    let session = cookie.unwrap().split(';').next().unwrap().to_owned();

    let (_, created) = call(
        Request::post("/api/v1/admin/agent-token")
            .header(header::HOST, "localhost:8080")
            .header(header::COOKIE, session)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from("{}"))
            .unwrap(),
    )
    .await;
    let token = created["token"].as_str().unwrap().to_owned();

    let text = String::from_utf8(logs.0.lock().unwrap().clone()).unwrap();
    assert!(text.contains("the agent token changed"), "{text}");
    assert!(!text.contains(&token), "the token is in the log: {text}");
}
