//! Spec: administration, "Setup code" (who receives it), "Create the
//! admin", "Login and sessions" and "Admin API" over HTTP; published-api,
//! "Setup state for the kiosk".

#![allow(clippy::unwrap_used, clippy::expect_used)] // tests may panic on bad test data

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::extract::connect_info::MockConnectInfo;
use axum::http::{Request, StatusCode, header};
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
use jukelight_domain::{MusicAssistantAddress, PlayerAddress, Settings};
use serde_json::{Value, json};
use tower::ServiceExt;

const KIOSK: SocketAddr =
    SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), 50000);
const PHONE: SocketAddr = SocketAddr::new(
    std::net::IpAddr::V4(std::net::Ipv4Addr::new(192, 168, 1, 20)),
    50000,
);
const PASSWORD: &str = "example-password";

struct TwoPlayers;

impl PlayerDiscovery for TwoPlayers {
    fn discover(&self, _wait: Duration) -> BoxFuture<'static, Vec<FoundPlayer>> {
        async {
            vec![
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
        }
        .boxed()
    }
}

/// A player answers at 192.168.1.40, a web page at 192.168.1.30, nothing
/// elsewhere.
struct TestProbe;

impl PlayerProbe for TestProbe {
    fn probe(
        &self,
        address: &PlayerAddress,
    ) -> BoxFuture<'static, Result<ProbedPlayer, ProbeError>> {
        let result = match address.host() {
            "192.168.1.40" => Ok(ProbedPlayer {
                name: "Example Player".into(),
                model: Some("Example Model".into()),
            }),
            "192.168.1.30" => Err(ProbeError::NotAPlayer),
            _ => Err(ProbeError::NoAnswer),
        };
        async move { result }.boxed()
    }
}

/// One Music Assistant server on the network.
struct OneServer;

impl MusicAssistantDiscovery for OneServer {
    fn discover(&self, _wait: Duration) -> BoxFuture<'static, Vec<FoundServer>> {
        async {
            vec![FoundServer {
                name: "Music Assistant".into(),
                address: MusicAssistantAddress::new("http://192.168.1.50:8095").unwrap(),
            }]
        }
        .boxed()
    }
}

/// Plugs by address: a Gen 3 with authentication at .60, a Gen 1 at .61,
/// something else at .62, nothing elsewhere.
struct TestPlugProbe;

impl PlugProbe for TestPlugProbe {
    fn test(
        &self,
        address: &jukelight_domain::PlugAddress,
    ) -> BoxFuture<'static, Result<ProbedPlug, PlugProbeError>> {
        let result = match address.host() {
            "192.168.1.60" => Ok(ProbedPlug {
                generation: 3,
                model: "S3PL-30110EU".into(),
                authentication: true,
            }),
            "192.168.1.61" => Err(PlugProbeError::ShellyGen1),
            "192.168.1.62" => Err(PlugProbeError::NotAShelly),
            _ => Err(PlugProbeError::NoAnswer),
        };
        async move { result }.boxed()
    }
}

struct Fixture {
    api: Router,
    settings: Arc<SettingsService>,
    secrets: Arc<InMemorySecrets>,
    music_assistant: Arc<FakeMusicAssistant>,
    plug: Arc<PlugSettings>,
    agent_tokens: Arc<AgentTokens>,
}

fn fixture() -> Fixture {
    let repository = Arc::new(InMemorySettings::default());
    let settings = Arc::new(
        SettingsService::open(Arc::clone(&repository) as _, Settings::default)
            .unwrap()
            .service,
    );
    let secrets = Arc::new(InMemorySecrets::default());
    let connection = Arc::new(
        MusicAssistantConnection::new(
            Arc::clone(&settings),
            Arc::clone(&secrets) as Arc<dyn SecretStore>,
            Arc::new(InMemorySettingsWithSecret::new(
                Arc::clone(&repository),
                Arc::clone(&secrets),
            )),
        )
        .unwrap(),
    );
    let music_assistant = Arc::new(FakeMusicAssistant::default());
    let plug = Arc::new(PlugSettings::new(
        Arc::clone(&settings),
        Arc::clone(&secrets) as Arc<dyn SecretStore>,
        Arc::new(InMemorySettingsWithSecret::new(
            Arc::clone(&repository),
            Arc::clone(&secrets),
        )),
    ));
    let agent_tokens = Arc::new(AgentTokens::new(
        Arc::new(InMemoryAgentToken::default()),
        Arc::new(FixedClock::at(1_000_000_000_000)),
    ));
    let admin = Arc::new(AdminService::new(
        Arc::new(InMemoryAdmin::default()),
        settings.subscribe(),
        false,
        Arc::new(FixedClock::at(1_000_000_000_000)),
    ));
    let api = admin_router(AdminApi {
        admin,
        settings: Arc::clone(&settings),
        discovery: Arc::new(TwoPlayers),
        probe: Arc::new(TestProbe),
        addresses: vec![
            "http://jukelight.local:8080/admin".into(),
            "http://192.168.1.10:8080/admin".into(),
        ],
        discovery_wait: Duration::ZERO,
        music_assistant: connection,
        music_assistant_login: Arc::clone(&music_assistant) as _,
        music_assistant_probe: Arc::clone(&music_assistant) as _,
        music_assistant_discovery: Arc::new(OneServer),
        plug: Arc::clone(&plug),
        agent_tokens: Arc::clone(&agent_tokens),
        plug_probe: Arc::new(TestPlugProbe),
    });
    Fixture {
        api,
        settings,
        secrets,
        music_assistant,
        plug,
        agent_tokens,
    }
}

struct Response {
    status: StatusCode,
    cookie: Option<String>,
    cache: Option<String>,
    body: Value,
}

/// Sends `request` from `from`; addressed to `localhost:8080`, as the
/// kiosk's browser does, unless it names another host.
async fn send(api: &Router, from: SocketAddr, mut request: Request<Body>) -> Response {
    if !request.headers().contains_key(header::HOST) {
        request
            .headers_mut()
            .insert(header::HOST, "localhost:8080".parse().unwrap());
    }
    let response = api
        .clone()
        .layer(MockConnectInfo(from))
        .oneshot(request)
        .await
        .unwrap();
    let status = response.status();
    let cookie = response
        .headers()
        .get(header::SET_COOKIE)
        .map(|v| v.to_str().unwrap().to_owned());
    let cache = response
        .headers()
        .get(header::CACHE_CONTROL)
        .map(|v| v.to_str().unwrap().to_owned());
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    // axum's own rejections (for example a form instead of JSON) are text.
    let body = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes)
            .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into_owned()))
    };
    Response {
        status,
        cookie,
        cache,
        body,
    }
}

fn get(path: &str, session: Option<&str>) -> Request<Body> {
    let mut request = Request::get(path);
    if let Some(session) = session {
        request = request.header(header::COOKIE, format!("jukelight_session={session}"));
    }
    request.body(Body::empty()).unwrap()
}

fn json_request(method: &str, path: &str, session: Option<&str>, body: &Value) -> Request<Body> {
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .header(header::CONTENT_TYPE, "application/json");
    if let Some(session) = session {
        request = request.header(
            header::COOKIE,
            format!("theme=dark; jukelight_session={session}"),
        );
    }
    request.body(Body::from(body.to_string())).unwrap()
}

/// The session token from a `Set-Cookie` header.
fn token(cookie: &str) -> String {
    cookie
        .split(';')
        .next()
        .unwrap()
        .strip_prefix("jukelight_session=")
        .unwrap()
        .to_owned()
}

async fn code(fixture: &Fixture) -> String {
    let setup = send(&fixture.api, KIOSK, get("/api/v1/setup", None)).await;
    setup.body["code"].as_str().unwrap().to_owned()
}

/// Creates the admin with the kiosk's code; returns the session token.
async fn create_admin(fixture: &Fixture) -> String {
    let code = code(fixture).await;
    let response = send(
        &fixture.api,
        PHONE,
        json_request(
            "POST",
            "/api/v1/admin/setup",
            None,
            &json!({"username": "admin", "password": PASSWORD, "code": code}),
        ),
    )
    .await;
    assert_eq!(response.status, StatusCode::CREATED, "{}", response.body);
    token(&response.cookie.unwrap())
}

mod setup_state {
    use super::*;

    #[tokio::test]
    async fn fresh_install_the_kiosks_own_browser() {
        let response = send(&fixture().api, KIOSK, get("/api/v1/setup", None)).await;
        assert_eq!(response.status, StatusCode::OK);
        assert_eq!(response.body["state"], "needs-admin");
        assert_eq!(response.body["player"], false);
        assert_eq!(
            response.body["addresses"],
            json!([
                "http://jukelight.local:8080/admin",
                "http://192.168.1.10:8080/admin"
            ])
        );
        assert_eq!(response.body["code"].as_str().unwrap().len(), 8);
        assert_eq!(response.cache.as_deref(), Some("no-store"));
    }

    #[tokio::test]
    async fn another_machine() {
        let response = send(&fixture().api, PHONE, get("/api/v1/setup", None)).await;
        assert_eq!(response.body["state"], "needs-admin");
        assert!(response.body.get("code").is_none(), "{}", response.body);
    }

    #[tokio::test]
    async fn through_a_proxy_on_the_same_machine() {
        for (name, value) in [
            ("x-forwarded-for", "192.168.1.20"),
            ("forwarded", "for=192.168.1.20"),
        ] {
            let request = Request::get("/api/v1/setup")
                .header(name, value)
                .body(Body::empty())
                .unwrap();
            let response = send(&fixture().api, KIOSK, request).await;
            assert!(
                response.body.get("code").is_none(),
                "{name}: {}",
                response.body
            );
        }
    }

    /// Found in review (#65): a page that rebinds its own name to 127.0.0.1
    /// in the kiosk's browser sends that name.
    #[tokio::test]
    async fn addressed_to_another_name() {
        for host in [
            "attacker.example:8080",
            "jukelight.local:8080",
            "192.168.1.10:8080",
        ] {
            let request = Request::get("/api/v1/setup")
                .header(header::HOST, host)
                .body(Body::empty())
                .unwrap();
            let response = send(&fixture().api, KIOSK, request).await;
            assert!(
                response.body.get("code").is_none(),
                "{host}: {}",
                response.body
            );
        }
    }

    #[tokio::test]
    async fn addressed_to_a_loopback_name() {
        for host in [
            "localhost",
            "127.0.0.1:8080",
            "[::1]:8080",
            "LOCALHOST:8080",
        ] {
            let request = Request::get("/api/v1/setup")
                .header(header::HOST, host)
                .body(Body::empty())
                .unwrap();
            let response = send(&fixture().api, KIOSK, request).await;
            assert!(
                response.body["code"].is_string(),
                "{host}: {}",
                response.body
            );
        }
    }

    #[tokio::test]
    async fn ipv6_loopback() {
        let kiosk = SocketAddr::new(std::net::IpAddr::V6(std::net::Ipv6Addr::LOCALHOST), 50000);
        let response = send(&fixture().api, kiosk, get("/api/v1/setup", None)).await;
        assert!(response.body["code"].is_string());
    }

    #[tokio::test]
    async fn ready() {
        let fixture = fixture();
        let session = create_admin(&fixture).await;
        send(
            &fixture.api,
            PHONE,
            json_request(
                "PUT",
                "/api/v1/admin/settings",
                Some(&session),
                &json!({"player": {"host": "192.168.1.40", "port": 11000}}),
            ),
        )
        .await;
        let response = send(&fixture.api, KIOSK, get("/api/v1/setup", None)).await;
        assert_eq!(response.body["state"], "ready");
        assert_eq!(response.body["player"], true);
        assert!(response.body.get("code").is_none());
    }
}

mod create_and_log_in {
    use super::*;

    #[tokio::test]
    async fn with_the_code() {
        let fixture = fixture();
        let code = code(&fixture).await;
        let response = send(
            &fixture.api,
            PHONE,
            json_request(
                "POST",
                "/api/v1/admin/setup",
                None,
                &json!({"username": "admin", "password": PASSWORD, "code": code}),
            ),
        )
        .await;
        assert_eq!(response.status, StatusCode::CREATED);
        let cookie = response.cookie.unwrap();
        assert!(cookie.contains("HttpOnly"), "{cookie}");
        assert!(cookie.contains("SameSite=Strict"), "{cookie}");
        assert!(cookie.contains("Path=/"), "{cookie}");
        assert!(cookie.contains("Max-Age=2592000"), "{cookie}");
        let session = token(&cookie);
        let me = send(
            &fixture.api,
            PHONE,
            get("/api/v1/admin/session", Some(&session)),
        )
        .await;
        assert_eq!(me.body["username"], "admin");
    }

    #[tokio::test]
    async fn wrong_code() {
        let fixture = fixture();
        code(&fixture).await;
        let response = send(
            &fixture.api,
            PHONE,
            json_request(
                "POST",
                "/api/v1/admin/setup",
                None,
                &json!({"username": "admin", "password": PASSWORD, "code": "WRONGCDE"}),
            ),
        )
        .await;
        assert_eq!(response.status, StatusCode::FORBIDDEN);
        assert_eq!(response.body["reason"], "wrong-code");
        assert!(response.cookie.is_none());
    }

    #[tokio::test]
    async fn admin_already_exists() {
        let fixture = fixture();
        create_admin(&fixture).await;
        let response = send(
            &fixture.api,
            PHONE,
            json_request(
                "POST",
                "/api/v1/admin/setup",
                None,
                &json!({"username": "other", "password": PASSWORD}),
            ),
        )
        .await;
        assert_eq!(response.status, StatusCode::CONFLICT);
    }

    #[tokio::test]
    async fn short_password() {
        let fixture = fixture();
        let code = code(&fixture).await;
        let response = send(
            &fixture.api,
            PHONE,
            json_request(
                "POST",
                "/api/v1/admin/setup",
                None,
                &json!({"username": "admin", "password": "123456789", "code": code}),
            ),
        )
        .await;
        assert_eq!(response.status, StatusCode::BAD_REQUEST);
        assert_eq!(response.body["reason"], "short-password");
    }

    #[tokio::test]
    async fn log_in_and_out() {
        let fixture = fixture();
        create_admin(&fixture).await;
        let login = send(
            &fixture.api,
            PHONE,
            json_request(
                "POST",
                "/api/v1/admin/login",
                None,
                &json!({"username": "admin", "password": PASSWORD}),
            ),
        )
        .await;
        assert_eq!(login.status, StatusCode::NO_CONTENT);
        let session = token(&login.cookie.unwrap());

        let logout = send(
            &fixture.api,
            PHONE,
            json_request("POST", "/api/v1/admin/logout", Some(&session), &json!({})),
        )
        .await;
        assert_eq!(logout.status, StatusCode::NO_CONTENT);
        assert!(logout.cookie.unwrap().contains("Max-Age=0"));
        let after = send(
            &fixture.api,
            PHONE,
            get("/api/v1/admin/settings", Some(&session)),
        )
        .await;
        assert_eq!(after.status, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn wrong_password() {
        let fixture = fixture();
        create_admin(&fixture).await;
        let response = send(
            &fixture.api,
            PHONE,
            json_request(
                "POST",
                "/api/v1/admin/login",
                None,
                &json!({"username": "admin", "password": "wrong-password"}),
            ),
        )
        .await;
        assert_eq!(response.status, StatusCode::UNAUTHORIZED);
        assert_eq!(response.body["reason"], "wrong-credentials");
    }

    #[tokio::test]
    async fn too_many_failures() {
        let fixture = fixture();
        create_admin(&fixture).await;
        let attempt = |password: &'static str| {
            json_request(
                "POST",
                "/api/v1/admin/login",
                None,
                &json!({"username": "admin", "password": password}),
            )
        };
        for _ in 0..5 {
            send(&fixture.api, PHONE, attempt("wrong-password")).await;
        }
        let response = send(&fixture.api, PHONE, attempt(PASSWORD)).await;
        assert_eq!(response.status, StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(
            response.body["error"],
            "too many attempts; try again in a minute"
        );
    }
}

mod admin_api {
    use super::*;

    #[tokio::test]
    async fn without_a_session() {
        let fixture = fixture();
        for path in [
            "/api/v1/admin/settings",
            "/api/v1/admin/session",
            "/api/v1/admin/players",
        ] {
            let response = send(&fixture.api, PHONE, get(path, None)).await;
            assert_eq!(response.status, StatusCode::UNAUTHORIZED, "{path}");
            assert!(response.body.get("graceMinutes").is_none());
        }
        let response = send(
            &fixture.api,
            PHONE,
            get("/api/v1/admin/settings", Some("forged")),
        )
        .await;
        assert_eq!(response.status, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn read_the_settings() {
        let fixture = fixture();
        let session = create_admin(&fixture).await;
        let response = send(
            &fixture.api,
            PHONE,
            get("/api/v1/admin/settings", Some(&session)),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK);
        assert_eq!(
            response.body,
            json!({
                "player": null,
                "graceMinutes": 10,
                "inputLimitMinutes": 90,
                "speakerNames": {},
                "outputSpeaker": null,
            })
        );
        assert_eq!(response.cache.as_deref(), Some("no-store"));
    }

    #[tokio::test]
    async fn change_the_settings() {
        let fixture = fixture();
        let session = create_admin(&fixture).await;
        let response = send(
            &fixture.api,
            PHONE,
            json_request(
                "PUT",
                "/api/v1/admin/settings",
                Some(&session),
                &json!({
                    "graceMinutes": 5,
                    "player": {"host": "192.168.1.40"},
                    "speakerNames": {"Example Portable Speaker": "Kitchen"},
                    "outputSpeaker": "Example Speaker",
                }),
            ),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.body);
        assert_eq!(response.body["graceMinutes"], 5);
        assert_eq!(
            response.body["player"],
            json!({"host": "192.168.1.40", "port": 11000})
        );
        assert_eq!(fixture.settings.current().grace(), Duration::from_mins(5));
        assert_eq!(
            fixture.settings.current().output_speaker(),
            Some("Example Speaker")
        );

        // null clears; a missing key keeps.
        let cleared = send(
            &fixture.api,
            PHONE,
            json_request(
                "PUT",
                "/api/v1/admin/settings",
                Some(&session),
                &json!({"outputSpeaker": null}),
            ),
        )
        .await;
        assert_eq!(cleared.body["outputSpeaker"], Value::Null);
        assert_eq!(cleared.body["graceMinutes"], 5);
    }

    #[tokio::test]
    async fn refused_values() {
        let fixture = fixture();
        let session = create_admin(&fixture).await;
        let response = send(
            &fixture.api,
            PHONE,
            json_request(
                "PUT",
                "/api/v1/admin/settings",
                Some(&session),
                &json!({"graceMinutes": 2000, "player": {"host": " "}}),
            ),
        )
        .await;
        assert_eq!(response.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            response.body["errors"],
            json!([
                {"field": "player.host", "message": "required"},
                {"field": "graceMinutes", "message": "expected whole minutes from 0 to 1440"},
            ])
        );
        assert_eq!(fixture.settings.current(), Settings::default());
    }

    #[tokio::test]
    async fn not_json() {
        let fixture = fixture();
        let session = create_admin(&fixture).await;
        let request = Request::put("/api/v1/admin/settings")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .header(header::COOKIE, format!("jukelight_session={session}"))
            .body(Body::from("graceMinutes=5"))
            .unwrap();
        let response = send(&fixture.api, PHONE, request).await;
        assert_eq!(response.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
        assert_eq!(fixture.settings.current().grace(), Duration::from_mins(10));
    }

    #[tokio::test]
    async fn log_out_without_a_session() {
        let fixture = fixture();
        let session = create_admin(&fixture).await;
        let logout = send(
            &fixture.api,
            PHONE,
            json_request("POST", "/api/v1/admin/logout", None, &json!({})),
        )
        .await;
        assert_eq!(logout.status, StatusCode::NO_CONTENT);
        assert!(logout.cookie.unwrap().contains("Max-Age=0"));
        let still = send(
            &fixture.api,
            PHONE,
            get("/api/v1/admin/session", Some(&session)),
        )
        .await;
        assert_eq!(still.status, StatusCode::OK, "other sessions stay");
    }

    #[tokio::test]
    async fn logout_needs_json_too() {
        let fixture = fixture();
        let session = create_admin(&fixture).await;
        let request = Request::post("/api/v1/admin/logout")
            .header(header::COOKIE, format!("jukelight_session={session}"))
            .body(Body::empty())
            .unwrap();
        let response = send(&fixture.api, PHONE, request).await;
        assert_eq!(response.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
        let still = send(
            &fixture.api,
            PHONE,
            get("/api/v1/admin/session", Some(&session)),
        )
        .await;
        assert_eq!(still.status, StatusCode::OK);
    }

    #[tokio::test]
    async fn find_players() {
        let fixture = fixture();
        let session = create_admin(&fixture).await;
        let response = send(
            &fixture.api,
            PHONE,
            get("/api/v1/admin/players", Some(&session)),
        )
        .await;
        assert_eq!(
            response.body["players"],
            json!([
                {"name": "Example Kitchen Player", "host": "192.168.1.41", "port": 11000},
                {"name": "Example Player", "host": "192.168.1.40", "port": 11000},
            ])
        );
    }

    #[tokio::test]
    async fn test_an_address() {
        let fixture = fixture();
        let session = create_admin(&fixture).await;
        let test = |host: &str| {
            json_request(
                "POST",
                "/api/v1/admin/players/test",
                Some(&session),
                &json!({"host": host, "port": 11000}),
            )
        };

        let answers = send(&fixture.api, PHONE, test("192.168.1.40")).await;
        assert_eq!(answers.status, StatusCode::OK);
        assert_eq!(
            answers.body,
            json!({"name": "Example Player", "model": "Example Model"})
        );

        let nothing = send(&fixture.api, PHONE, test("192.168.1.99")).await;
        assert_eq!(nothing.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(nothing.body["reason"], "no-answer");

        let other = send(&fixture.api, PHONE, test("192.168.1.30")).await;
        assert_eq!(other.body["reason"], "not-a-player");

        let invalid = send(&fixture.api, PHONE, test("http://192.168.1.40")).await;
        assert_eq!(invalid.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(invalid.body["errors"][0]["field"], "player.host");
    }
}

/// Spec: published-api, "Admin app files".
mod admin_app_files {
    use super::*;

    async fn page(path: &str) -> (StatusCode, String, Option<String>, Option<String>) {
        let response = fixture()
            .api
            .layer(MockConnectInfo(PHONE))
            .oneshot(Request::get(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let header = |name| {
            response
                .headers()
                .get(name)
                .map(|value: &header::HeaderValue| value.to_str().unwrap().to_owned())
        };
        let content_type = header(header::CONTENT_TYPE);
        let cache = header(header::CACHE_CONTROL);
        let body = response.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            String::from_utf8_lossy(&body).into_owned(),
            content_type,
            cache,
        )
    }

    #[tokio::test]
    async fn open_the_admin_app() {
        for path in ["/admin", "/admin/"] {
            let (status, body, content_type, cache) = page(path).await;
            assert_eq!(status, StatusCode::OK, "{path}");
            assert!(content_type.unwrap().starts_with("text/html"));
            assert!(body.contains("<html"), "{path}");
            assert!(body.contains("admin"), "the admin app's page: {path}");
            assert_eq!(cache.as_deref(), Some("no-cache"));
        }
    }

    #[tokio::test]
    async fn reload_a_page_of_the_app() {
        let (status, body, _, _) = page("/admin/settings").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, page("/admin").await.1);
    }

    #[tokio::test]
    async fn a_missing_asset_is_not_the_page() {
        let (status, _, _, _) = page("/admin/assets/missing-0123.js").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
}

mod music_assistant {
    //! Spec: administration, "Admin API" (the Music Assistant scenarios),
    //! and secrets, "Secrets never leave Jukelight" ("Reading the
    //! connection").

    use super::*;
    use jukelight_application::{LoginError, Secret, SecretName, SecretValue, TestError};

    const PATH: &str = "/api/v1/admin/music-assistant";
    const URL: &str = "http://192.168.1.50:8095";

    fn login_body() -> Value {
        json!({"address": URL, "username": "jukelight", "password": "example-ma-password"})
    }

    #[tokio::test]
    async fn without_a_session_nothing_is_answered() {
        let fixture = fixture();
        for request in [
            get(PATH, None),
            get(&format!("{PATH}/servers"), None),
            json_request("POST", PATH, None, &login_body()),
            json_request("DELETE", PATH, None, &json!({})),
        ] {
            let response = send(&fixture.api, PHONE, request).await;
            assert_eq!(
                response.status,
                StatusCode::UNAUTHORIZED,
                "{}",
                response.body
            );
        }
        assert_eq!(fixture.music_assistant.logins(), 0);
    }

    #[tokio::test]
    async fn read_the_connection_when_none_is_stored() {
        let fixture = fixture();
        let session = create_admin(&fixture).await;
        let response = send(&fixture.api, PHONE, get(PATH, Some(&session))).await;
        assert_eq!(response.status, StatusCode::OK);
        assert_eq!(response.body, json!({"address": null, "token": "not-set"}));
        assert_eq!(response.cache.as_deref(), Some("no-store"));
    }

    #[tokio::test]
    async fn connect_with_a_login_then_read_the_connection() {
        let fixture = fixture();
        let session = create_admin(&fixture).await;

        let response = send(
            &fixture.api,
            PHONE,
            json_request("POST", PATH, Some(&session), &login_body()),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.body);
        assert_eq!(response.body, json!({"address": URL, "token": "set"}));
        assert_eq!(
            fixture
                .secrets
                .get(SecretName::MusicAssistantToken)
                .unwrap(),
            SecretValue::Set(Secret::new("example-created-token"))
        );
        assert_eq!(
            fixture
                .settings
                .current()
                .music_assistant()
                .map(MusicAssistantAddress::as_str),
            Some(URL)
        );

        let read = send(&fixture.api, PHONE, get(PATH, Some(&session))).await;
        assert_eq!(read.body, json!({"address": URL, "token": "set"}));
        assert!(!read.body.to_string().contains("example-created-token"));
    }

    #[tokio::test]
    async fn connect_with_a_token() {
        let fixture = fixture();
        let session = create_admin(&fixture).await;
        let response = send(
            &fixture.api,
            PHONE,
            json_request(
                "POST",
                PATH,
                Some(&session),
                &json!({"address": URL, "token": "example-pasted-token"}),
            ),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.body);
        assert_eq!(fixture.music_assistant.logins(), 0);
        assert_eq!(
            fixture.music_assistant.tested(),
            [Secret::new("example-pasted-token")]
        );
        assert!(!response.body.to_string().contains("example-pasted-token"));
    }

    #[tokio::test]
    async fn connecting_fails_with_a_reason_and_stores_nothing() {
        for (login, test, reason) in [
            (Err(LoginError::WrongCredentials), None, "wrong-credentials"),
            (Err(LoginError::NotAllowed), None, "not-allowed"),
            (Err(LoginError::NoAnswer), None, "no-answer"),
            (
                Err(LoginError::NotMusicAssistant),
                None,
                "not-music-assistant",
            ),
            (
                Ok(Secret::new("example-created-token")),
                Some(TestError::TokenRefused),
                "token-refused",
            ),
        ] {
            let fixture = fixture();
            let session = create_admin(&fixture).await;
            fixture.music_assistant.answer_login(login);
            if let Some(error) = test {
                fixture.music_assistant.answer_test(Err(error));
            }

            let response = send(
                &fixture.api,
                PHONE,
                json_request("POST", PATH, Some(&session), &login_body()),
            )
            .await;

            assert_eq!(
                response.status,
                StatusCode::UNPROCESSABLE_ENTITY,
                "{reason}"
            );
            assert_eq!(response.body["reason"], reason);
            assert!(!response.body.to_string().contains("example-ma-password"));
            assert_eq!(
                fixture.settings.current().music_assistant(),
                None,
                "{reason}"
            );
            assert_eq!(
                fixture
                    .secrets
                    .get(SecretName::MusicAssistantToken)
                    .unwrap(),
                SecretValue::NotSet,
                "{reason}"
            );
        }
    }

    #[tokio::test]
    async fn an_invalid_address_is_a_field_error() {
        let fixture = fixture();
        let session = create_admin(&fixture).await;
        let response = send(
            &fixture.api,
            PHONE,
            json_request(
                "POST",
                PATH,
                Some(&session),
                &json!({"address": "ftp://192.168.1.50", "token": "example-pasted-token"}),
            ),
        )
        .await;
        assert_eq!(response.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(response.body["errors"][0]["field"], "address");
        assert_eq!(fixture.music_assistant.tested(), []);
    }

    #[tokio::test]
    async fn neither_a_password_nor_a_token_is_refused() {
        let fixture = fixture();
        let session = create_admin(&fixture).await;
        let response = send(
            &fixture.api,
            PHONE,
            json_request("POST", PATH, Some(&session), &json!({"address": URL})),
        )
        .await;
        assert_eq!(response.status, StatusCode::BAD_REQUEST);
        assert_eq!(response.body["reason"], "missing-credentials");
    }

    #[tokio::test]
    async fn disconnect() {
        let fixture = fixture();
        let session = create_admin(&fixture).await;
        send(
            &fixture.api,
            PHONE,
            json_request("POST", PATH, Some(&session), &login_body()),
        )
        .await;

        let response = send(
            &fixture.api,
            PHONE,
            json_request("DELETE", PATH, Some(&session), &json!({})),
        )
        .await;

        assert_eq!(response.status, StatusCode::OK, "{}", response.body);
        assert_eq!(response.body, json!({"address": null, "token": "not-set"}));
        assert_eq!(fixture.settings.current().music_assistant(), None);
    }

    #[tokio::test]
    async fn changes_must_send_json() {
        let fixture = fixture();
        let session = create_admin(&fixture).await;
        for method in ["POST", "DELETE"] {
            let request = Request::builder()
                .method(method)
                .uri(PATH)
                .header(header::COOKIE, format!("jukelight_session={session}"))
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from(
                    "address=http%3A%2F%2F192.168.1.50%3A8095&token=x",
                ))
                .unwrap();
            let response = send(&fixture.api, PHONE, request).await;
            assert_eq!(
                response.status,
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "{method}"
            );
        }
        assert_eq!(fixture.music_assistant.tested(), []);
    }

    #[tokio::test]
    async fn find_servers() {
        let fixture = fixture();
        let session = create_admin(&fixture).await;
        let response = send(
            &fixture.api,
            PHONE,
            get(&format!("{PATH}/servers"), Some(&session)),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK);
        assert_eq!(
            response.body,
            json!({"servers": [{"name": "Music Assistant", "address": URL}]})
        );
    }

    /// Found in review (#71): the whole media type counts, not its start.
    #[tokio::test]
    async fn disconnect_needs_exactly_json() {
        let fixture = fixture();
        let session = create_admin(&fixture).await;
        send(
            &fixture.api,
            PHONE,
            json_request("POST", PATH, Some(&session), &login_body()),
        )
        .await;
        let disconnect = |content_type: &str| {
            Request::builder()
                .method("DELETE")
                .uri(PATH)
                .header(header::COOKIE, format!("jukelight_session={session}"))
                .header(header::CONTENT_TYPE, content_type)
                .body(Body::from("{}"))
                .unwrap()
        };

        let refused = send(&fixture.api, PHONE, disconnect("application/jsonp")).await;
        assert_eq!(refused.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
        assert!(
            fixture.settings.current().music_assistant().is_some(),
            "still connected"
        );

        let accepted = send(
            &fixture.api,
            PHONE,
            disconnect("Application/JSON; charset=utf-8"),
        )
        .await;
        assert_eq!(accepted.status, StatusCode::OK, "{}", accepted.body);
        assert_eq!(fixture.settings.current().music_assistant(), None);
    }
}

mod agent_plug {
    //! Spec: plug, "Plug settings for the display agent".

    use super::*;
    use base64::Engine as _;
    use jukelight_application::Secret;
    use jukelight_domain::PlugKind;

    const PATH: &str = "/api/v1/agent/plug";

    fn with_token(token: Option<&str>) -> Request<Body> {
        let mut request = Request::get(PATH);
        if let Some(token) = token {
            request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
        }
        request.body(Body::empty()).unwrap()
    }

    fn store_plug(fixture: &Fixture) {
        fixture
            .plug
            .store(
                PlugKind::ShellyGen2,
                "192.168.1.60",
                Some(Secret::new("example-plug-password")),
            )
            .unwrap();
    }

    #[tokio::test]
    async fn the_agent_asks() {
        let fixture = fixture();
        store_plug(&fixture);
        let (token, _) = fixture.agent_tokens.create().unwrap();

        let response = send(&fixture.api, KIOSK, with_token(Some(token.expose()))).await;

        assert_eq!(response.status, StatusCode::OK);
        assert_eq!(response.cache.as_deref(), Some("no-store"));
        let encoded = base64::engine::general_purpose::STANDARD.encode("example-plug-password");
        assert_eq!(
            response.body,
            Value::String(format!(
                "kind shelly\naddress 192.168.1.60\npassword-base64 {encoded}\n"
            ))
        );
    }

    #[tokio::test]
    async fn without_a_password_there_is_no_password_line() {
        let fixture = fixture();
        fixture
            .plug
            .store(PlugKind::ShellyGen2, "192.168.1.60", None)
            .unwrap();
        let (token, _) = fixture.agent_tokens.create().unwrap();
        let response = send(&fixture.api, KIOSK, with_token(Some(token.expose()))).await;
        assert_eq!(
            response.body,
            Value::String("kind shelly\naddress 192.168.1.60\n".into())
        );
    }

    #[tokio::test]
    async fn no_plug() {
        let fixture = fixture();
        let (token, _) = fixture.agent_tokens.create().unwrap();
        let response = send(&fixture.api, KIOSK, with_token(Some(token.expose()))).await;
        assert_eq!(response.status, StatusCode::OK);
        assert_eq!(response.body, Value::String("none\n".into()));
    }

    #[tokio::test]
    async fn a_wrong_or_missing_token() {
        let fixture = fixture();
        store_plug(&fixture);
        let (old, _) = fixture.agent_tokens.create().unwrap();
        let (_current, _) = fixture.agent_tokens.create().unwrap();
        for token in [None, Some(old.expose()), Some("example-token")] {
            let response = send(&fixture.api, KIOSK, with_token(token)).await;
            assert_eq!(response.status, StatusCode::UNAUTHORIZED, "{token:?}");
            assert!(!response.body.to_string().contains("192.168.1.60"));
        }
    }

    #[tokio::test]
    async fn another_machine_or_a_proxy() {
        let fixture = fixture();
        store_plug(&fixture);
        let (token, _) = fixture.agent_tokens.create().unwrap();

        let from_phone = send(&fixture.api, PHONE, with_token(Some(token.expose()))).await;
        assert_eq!(from_phone.status, StatusCode::FORBIDDEN);

        let mut proxied = with_token(Some(token.expose()));
        proxied
            .headers_mut()
            .insert("x-forwarded-for", "192.168.1.20".parse().unwrap());
        let through_proxy = send(&fixture.api, KIOSK, proxied).await;
        assert_eq!(through_proxy.status, StatusCode::FORBIDDEN);

        let mut other_name = with_token(Some(token.expose()));
        other_name
            .headers_mut()
            .insert(header::HOST, "jukelight.local:8080".parse().unwrap());
        let by_name = send(&fixture.api, KIOSK, other_name).await;
        assert_eq!(by_name.status, StatusCode::FORBIDDEN);

        let encoded = base64::engine::general_purpose::STANDARD.encode("example-plug-password");
        for response in [from_phone, through_proxy, by_name] {
            let body = response.body.to_string();
            assert!(!body.contains("192.168.1.60"), "{body}");
            assert!(!body.contains(&encoded), "the encoded password: {body}");
            assert!(
                !body.contains("example-plug-password"),
                "the password: {body}"
            );
        }
    }
}

mod plug_routes {
    //! Spec: administration, "Admin API" (the plug and the agent token).

    use super::*;
    use jukelight_application::{Secret, SecretName, SecretValue};

    const PLUG: &str = "/api/v1/admin/plug";
    const TOKEN: &str = "/api/v1/admin/agent-token";

    fn store(session: &str, body: &Value) -> Request<Body> {
        json_request("PUT", PLUG, Some(session), body)
    }

    fn with_password() -> Value {
        json!({"kind": "shelly", "address": "192.168.1.60", "password": "example-plug-password"})
    }

    #[tokio::test]
    async fn without_a_session_nothing_is_answered() {
        let fixture = fixture();
        for request in [
            get(PLUG, None),
            json_request("PUT", PLUG, None, &with_password()),
            json_request("DELETE", PLUG, None, &json!({})),
            json_request(
                "POST",
                &format!("{PLUG}/test"),
                None,
                &json!({"address": "192.168.1.60"}),
            ),
            get(TOKEN, None),
            json_request("POST", TOKEN, None, &json!({})),
        ] {
            let response = send(&fixture.api, PHONE, request).await;
            assert_eq!(
                response.status,
                StatusCode::UNAUTHORIZED,
                "{}",
                response.body
            );
        }
        assert_eq!(fixture.agent_tokens.status().unwrap(), None);
        assert_eq!(fixture.settings.current().plug(), None);
    }

    #[tokio::test]
    async fn no_plug_at_first() {
        let fixture = fixture();
        let session = create_admin(&fixture).await;
        let response = send(&fixture.api, PHONE, get(PLUG, Some(&session))).await;
        assert_eq!(response.status, StatusCode::OK);
        assert_eq!(
            response.body,
            json!({"kind": null, "address": null, "password": "not-set"})
        );
    }

    #[tokio::test]
    async fn store_the_plug() {
        let fixture = fixture();
        let session = create_admin(&fixture).await;
        let response = send(&fixture.api, PHONE, store(&session, &with_password())).await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.body);
        assert_eq!(
            response.body,
            json!({"kind": "shelly", "address": "192.168.1.60", "password": "set"})
        );
        assert_eq!(response.cache.as_deref(), Some("no-store"));
        let read = send(&fixture.api, PHONE, get(PLUG, Some(&session))).await;
        assert!(!read.body.to_string().contains("example-plug-password"));
    }

    #[tokio::test]
    async fn change_the_plugs_address_only() {
        let fixture = fixture();
        let session = create_admin(&fixture).await;
        send(&fixture.api, PHONE, store(&session, &with_password())).await;
        for body in [
            json!({"kind": "shelly", "address": "192.168.1.61"}),
            json!({"kind": "shelly", "address": "192.168.1.61", "password": ""}),
        ] {
            let response = send(&fixture.api, PHONE, store(&session, &body)).await;
            assert_eq!(response.body["address"], "192.168.1.61");
            assert_eq!(response.body["password"], "set");
        }
        assert_eq!(
            fixture.secrets.get(SecretName::PlugPassword).unwrap(),
            SecretValue::Set(Secret::new("example-plug-password"))
        );
    }

    #[tokio::test]
    async fn an_invalid_address_or_kind_is_refused() {
        let fixture = fixture();
        let session = create_admin(&fixture).await;
        let address = send(
            &fixture.api,
            PHONE,
            store(
                &session,
                &json!({"kind": "shelly", "address": "192.168.1.60:80"}),
            ),
        )
        .await;
        assert_eq!(address.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(address.body["errors"][0]["field"], "address");
        let kind = send(
            &fixture.api,
            PHONE,
            store(
                &session,
                &json!({"kind": "other", "address": "192.168.1.60"}),
            ),
        )
        .await;
        assert_eq!(kind.status, StatusCode::BAD_REQUEST);
        assert_eq!(kind.body["reason"], "unknown-kind");
        assert_eq!(fixture.settings.current().plug(), None);
    }

    #[tokio::test]
    async fn remove_the_plug() {
        let fixture = fixture();
        let session = create_admin(&fixture).await;
        send(&fixture.api, PHONE, store(&session, &with_password())).await;
        let response = send(
            &fixture.api,
            PHONE,
            json_request("DELETE", PLUG, Some(&session), &json!({})),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.body);
        assert_eq!(
            response.body,
            json!({"kind": null, "address": null, "password": "not-set"})
        );
    }

    #[tokio::test]
    async fn test_a_plug() {
        let fixture = fixture();
        let session = create_admin(&fixture).await;
        let test = |address: &str| {
            json_request(
                "POST",
                &format!("{PLUG}/test"),
                Some(&session),
                &json!({"address": address}),
            )
        };
        let gen3 = send(&fixture.api, PHONE, test("192.168.1.60")).await;
        assert_eq!(gen3.status, StatusCode::OK);
        assert_eq!(
            gen3.body,
            json!({"generation": 3, "model": "S3PL-30110EU", "authentication": true})
        );
        for (address, reason) in [
            ("192.168.1.61", "shelly-gen-1"),
            ("192.168.1.62", "not-a-shelly"),
            ("192.168.1.99", "no-answer"),
        ] {
            let response = send(&fixture.api, PHONE, test(address)).await;
            assert_eq!(
                response.status,
                StatusCode::UNPROCESSABLE_ENTITY,
                "{address}"
            );
            assert_eq!(response.body["reason"], reason, "{address}");
        }
        let invalid = send(&fixture.api, PHONE, test("http://192.168.1.60")).await;
        assert_eq!(invalid.body["errors"][0]["field"], "address");
    }

    #[tokio::test]
    async fn changes_must_send_json() {
        let fixture = fixture();
        let session = create_admin(&fixture).await;
        for (method, path) in [("PUT", PLUG), ("DELETE", PLUG), ("POST", TOKEN)] {
            let request = Request::builder()
                .method(method)
                .uri(path)
                .header(header::COOKIE, format!("jukelight_session={session}"))
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from("kind=shelly&address=192.168.1.60"))
                .unwrap();
            let response = send(&fixture.api, PHONE, request).await;
            assert_eq!(
                response.status,
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "{method} {path}"
            );
        }
        assert_eq!(fixture.agent_tokens.status().unwrap(), None);
    }

    #[tokio::test]
    async fn create_the_agent_token() {
        let fixture = fixture();
        let session = create_admin(&fixture).await;
        let before = send(&fixture.api, PHONE, get(TOKEN, Some(&session))).await;
        assert_eq!(before.body, json!({"exists": false, "createdAt": null}));

        let first = send(
            &fixture.api,
            PHONE,
            json_request("POST", TOKEN, Some(&session), &json!({})),
        )
        .await;
        assert_eq!(first.status, StatusCode::CREATED, "{}", first.body);
        assert_eq!(first.cache.as_deref(), Some("no-store"));
        let token = first.body["token"].as_str().unwrap().to_owned();
        assert_eq!(token.len(), 64);
        assert!(fixture.agent_tokens.check(&token).unwrap());

        let read = send(&fixture.api, PHONE, get(TOKEN, Some(&session))).await;
        assert_eq!(read.body["exists"], true);
        assert_eq!(read.body["createdAt"], first.body["createdAt"]);
        assert!(
            !read.body.to_string().contains(&token),
            "the token shows only once"
        );

        send(
            &fixture.api,
            PHONE,
            json_request("POST", TOKEN, Some(&session), &json!({})),
        )
        .await;
        assert!(
            !fixture.agent_tokens.check(&token).unwrap(),
            "an earlier token no longer works"
        );
    }
}
