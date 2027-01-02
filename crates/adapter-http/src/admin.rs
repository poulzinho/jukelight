//! The admin API (`/api/v1/admin/*`) and the kiosk's setup state
//! (`/api/v1/setup`). Admin requests need a session cookie; requests that
//! change something must send JSON, which, with `SameSite=Strict`, keeps
//! other sites from sending them.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::extract::{ConnectInfo, Path, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{get, post};
use jukelight_application::{
    AdminError, AdminService, AgentTokens, ChangeError, ConnectError, ConnectionStatus,
    Credentials, FoundPlayer, LoginError, MusicAssistantConnection, MusicAssistantDiscovery,
    MusicAssistantLogin, MusicAssistantProbe, NewAdmin, PlayerDiscovery, PlayerProbe, PlugSettings,
    ProbeError, Secret, Session, SettingsService, SetupState, StorageError, TestError, TokenState,
};
use jukelight_application::{PlugProbe, PlugProbeError, PlugStatus};
use jukelight_domain::{
    DEFAULT_PLAYER_PORT, MusicAssistantAddress, PlayerAddress, RefusedField, SettingField,
    Settings, SettingsChange,
};
use jukelight_domain::{PlugAddress, PlugKind};
use rust_embed::RustEmbed;
use serde::{Deserialize, Deserializer, Serialize};

/// The admin app's build, embedded at compile time (see build.rs).
#[derive(RustEmbed)]
#[folder = "$OUT_DIR/admin"]
struct AdminApp;

const COOKIE: &str = "jukelight_session";
/// 30 days, as long as a session.
const COOKIE_MAX_AGE: u64 = 30 * 24 * 60 * 60;

/// What the admin API needs.
pub struct AdminApi {
    pub admin: Arc<AdminService>,
    pub settings: Arc<SettingsService>,
    pub discovery: Arc<dyn PlayerDiscovery>,
    pub probe: Arc<dyn PlayerProbe>,
    /// The admin app's addresses, for the kiosk's "Set me up" screen.
    pub addresses: Vec<String>,
    /// How long a search for players or Music Assistant servers listens.
    pub discovery_wait: Duration,
    /// The stored Music Assistant connection.
    pub music_assistant: Arc<MusicAssistantConnection>,
    pub music_assistant_login: Arc<dyn MusicAssistantLogin>,
    pub music_assistant_probe: Arc<dyn MusicAssistantProbe>,
    pub music_assistant_discovery: Arc<dyn MusicAssistantDiscovery>,
    /// The smart plug's settings.
    pub plug: Arc<PlugSettings>,
    /// The display agent's token.
    pub agent_tokens: Arc<AgentTokens>,
    /// Tests a plug's address.
    pub plug_probe: Arc<dyn PlugProbe>,
}

type Api = Arc<AdminApi>;

/// The admin API's routes; serve them with connection info
/// (`into_make_service_with_connect_info`), which tells the kiosk's own
/// browser from the rest.
pub fn admin_router(api: AdminApi) -> Router {
    Router::new()
        .route("/api/v1/setup", get(setup_state))
        .route("/api/v1/admin/setup", post(create_admin))
        .route("/api/v1/admin/login", post(login))
        .route("/api/v1/admin/logout", post(logout))
        .route("/api/v1/admin/session", get(session))
        .route(
            "/api/v1/admin/settings",
            get(read_settings).put(change_settings),
        )
        .route("/api/v1/admin/players", get(find_players))
        .route("/api/v1/admin/players/test", post(test_player))
        .route(
            "/api/v1/admin/music-assistant",
            get(read_music_assistant)
                .post(connect_music_assistant)
                .delete(disconnect_music_assistant),
        )
        .route(
            "/api/v1/admin/music-assistant/servers",
            get(find_music_assistant_servers),
        )
        .route(
            "/api/v1/admin/plug",
            get(read_plug).put(store_plug).delete(remove_plug),
        )
        .route("/api/v1/admin/plug/test", post(test_plug))
        .route(
            "/api/v1/admin/agent-token",
            get(read_agent_token).post(create_agent_token),
        )
        .route("/api/v1/agent/plug", get(agent_plug))
        .route("/admin", get(admin_page))
        .route("/admin/", get(admin_page))
        .route("/admin/{*path}", get(admin_file))
        .with_state(Arc::new(api))
}

async fn admin_page() -> Response {
    serve_admin("index.html")
}

/// A file of the admin app; any other path gets its page, so the app's own
/// links work when reloaded. A missing built asset is a 404, not the page.
async fn admin_file(Path(path): Path<String>) -> Response {
    if AdminApp::get(&path).is_some() {
        serve_admin(&path)
    } else if path.starts_with("assets/") {
        StatusCode::NOT_FOUND.into_response()
    } else {
        serve_admin("index.html")
    }
}

fn serve_admin(path: &str) -> Response {
    let Some(file) = AdminApp::get(path) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    // Built assets carry a content hash in their name; the page itself must
    // always be fetched fresh.
    let cache = if path.starts_with("assets/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    (
        [
            (header::CONTENT_TYPE, file.metadata.mimetype().to_owned()),
            (header::CACHE_CONTROL, cache.to_owned()),
        ],
        Body::from(file.data.into_owned()),
    )
        .into_response()
}

#[derive(Serialize)]
struct SetupDto<'a> {
    state: &'static str,
    /// Whether a player is set: the kiosk can't tell from the snapshot
    /// before a set player reports.
    player: bool,
    addresses: &'a [String],
    #[serde(skip_serializing_if = "Option::is_none")]
    code: Option<String>,
}

async fn setup_state(
    State(api): State<Api>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    let from_this_machine = from_this_machine(peer, &headers);
    let admin = Arc::clone(&api.admin);
    match blocking(move || admin.setup(from_this_machine)).await {
        Ok(view) => no_store(Json(SetupDto {
            state: match view.state {
                SetupState::NeedsAdmin => "needs-admin",
                SetupState::NeedsPlayer => "needs-player",
                SetupState::Ready => "ready",
            },
            player: view.player,
            addresses: &api.addresses,
            code: view.code,
        })),
        Err(error) => storage_failed(&error),
    }
}

/// Only a loopback peer without forwarding headers (a proxy on this
/// machine forwards other machines' requests), addressed to a loopback
/// name: a page that rebinds its own name to 127.0.0.1 in the kiosk's
/// browser sends its own name.
fn from_this_machine(peer: SocketAddr, headers: &HeaderMap) -> bool {
    peer.ip().to_canonical().is_loopback()
        && !headers.contains_key(header::FORWARDED)
        && !headers.contains_key("x-forwarded-for")
        && headers
            .get(header::HOST)
            .and_then(|host| host.to_str().ok())
            .is_some_and(is_loopback_name)
}

/// For changes without a body to read: the same rule as every change,
/// JSON only, by the whole media type.
fn sends_json(headers: &HeaderMap) -> bool {
    headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .is_some_and(|media_type| media_type.trim().eq_ignore_ascii_case("application/json"))
}

#[derive(Serialize)]
struct PlugDto {
    kind: Option<&'static str>,
    address: Option<String>,
    /// `set`, `not-set` or `unreadable`; never the password.
    password: &'static str,
}

impl From<&PlugStatus> for PlugDto {
    fn from(status: &PlugStatus) -> Self {
        Self {
            kind: status.plug.as_ref().map(|plug| plug.kind.as_str()),
            address: status
                .plug
                .as_ref()
                .map(|plug| plug.address.host().to_owned()),
            password: match status.password {
                TokenState::Set => "set",
                TokenState::NotSet => "not-set",
                TokenState::Unreadable => "unreadable",
            },
        }
    }
}

/// A plug to store. An empty or missing password keeps the stored one; the
/// password becomes a `Secret` as the JSON is read.
#[derive(Deserialize)]
struct StorePlugDto {
    kind: String,
    address: String,
    #[serde(default, deserialize_with = "secret")]
    password: Option<Secret>,
}

#[derive(Deserialize)]
struct TestPlugDto {
    address: String,
}

#[derive(Serialize)]
struct ProbedPlugDto {
    generation: u32,
    model: String,
    authentication: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AgentTokenDto {
    exists: bool,
    created_at: Option<u64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct NewAgentTokenDto {
    token: String,
    created_at: u64,
}

async fn read_plug(State(api): State<Api>, headers: HeaderMap) -> Response {
    if let Err(denied) = logged_in(&api, &headers).await {
        return denied.into_response();
    }
    let plug = Arc::clone(&api.plug);
    match blocking(move || plug.status()).await {
        Ok(status) => no_store(Json(PlugDto::from(&status))),
        Err(error) => storage_failed(&error),
    }
}

async fn store_plug(
    State(api): State<Api>,
    headers: HeaderMap,
    Json(request): Json<StorePlugDto>,
) -> Response {
    if let Err(denied) = logged_in(&api, &headers).await {
        return denied.into_response();
    }
    let Some(kind) = PlugKind::from_name(&request.kind) else {
        return problem(
            StatusCode::BAD_REQUEST,
            "unknown-kind",
            "the only plug kind is shelly",
        );
    };
    let plug = Arc::clone(&api.plug);
    match blocking(move || plug.store(kind, &request.address, request.password)).await {
        Ok(status) => no_store(Json(PlugDto::from(&status))),
        Err(ChangeError::Refused(refused)) => refused_fields(refused.fields()),
        Err(ChangeError::Storage(error)) => storage_failed(&error),
    }
}

async fn remove_plug(State(api): State<Api>, headers: HeaderMap) -> Response {
    if !sends_json(&headers) {
        return StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response();
    }
    if let Err(denied) = logged_in(&api, &headers).await {
        return denied.into_response();
    }
    let plug = Arc::clone(&api.plug);
    match blocking(move || plug.remove()).await {
        Ok(status) => no_store(Json(PlugDto::from(&status))),
        Err(ChangeError::Refused(refused)) => refused_fields(refused.fields()),
        Err(ChangeError::Storage(error)) => storage_failed(&error),
    }
}

async fn test_plug(
    State(api): State<Api>,
    headers: HeaderMap,
    Json(request): Json<TestPlugDto>,
) -> Response {
    if let Err(denied) = logged_in(&api, &headers).await {
        return denied.into_response();
    }
    let address = match PlugAddress::new(&request.address) {
        Ok(address) => address,
        Err(refused) => return refused_fields(refused.fields()),
    };
    match api.plug_probe.test(&address).await {
        Ok(plug) => no_store(Json(ProbedPlugDto {
            generation: plug.generation,
            model: plug.model,
            authentication: plug.authentication,
        })),
        Err(error) => problem(
            StatusCode::UNPROCESSABLE_ENTITY,
            match error {
                PlugProbeError::NoAnswer => "no-answer",
                PlugProbeError::NotAShelly => "not-a-shelly",
                PlugProbeError::ShellyGen1 => "shelly-gen-1",
            },
            &error.to_string(),
        ),
    }
}

async fn read_agent_token(State(api): State<Api>, headers: HeaderMap) -> Response {
    if let Err(denied) = logged_in(&api, &headers).await {
        return denied.into_response();
    }
    let tokens = Arc::clone(&api.agent_tokens);
    match blocking(move || tokens.status()).await {
        Ok(created) => no_store(Json(AgentTokenDto {
            exists: created.is_some(),
            created_at: created.map(jukelight_domain::Timestamp::as_millis),
        })),
        Err(error) => storage_failed(&error),
    }
}

/// The only answer that ever holds the agent token.
async fn create_agent_token(State(api): State<Api>, headers: HeaderMap) -> Response {
    if !sends_json(&headers) {
        return StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response();
    }
    if let Err(denied) = logged_in(&api, &headers).await {
        return denied.into_response();
    }
    let tokens = Arc::clone(&api.agent_tokens);
    match blocking(move || tokens.create()).await {
        Ok((token, created_at)) => {
            tracing::info!("the agent token changed");
            (
                StatusCode::CREATED,
                no_store(Json(NewAgentTokenDto {
                    token: token.expose().to_owned(),
                    created_at: created_at.as_millis(),
                })),
            )
                .into_response()
        }
        Err(error) => storage_failed(&error),
    }
}

/// The display agent's plug settings (spec: plug, "Plug settings for the
/// display agent"): only from this machine, only with the agent token, as
/// plain text a shell script reads. The one answer that holds a secret.
async fn agent_plug(
    State(api): State<Api>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    let text = |status: StatusCode, body: String| {
        no_store((
            status,
            [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
            body,
        ))
    };
    if !from_this_machine(peer, &headers) {
        return text(StatusCode::FORBIDDEN, "only from this machine\n".into());
    }
    let token = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .map(str::to_owned);
    let Some(token) = token else {
        return text(StatusCode::UNAUTHORIZED, "send the agent token\n".into());
    };
    let tokens = Arc::clone(&api.agent_tokens);
    match blocking(move || tokens.check(&token)).await {
        Ok(true) => {}
        Ok(false) => return text(StatusCode::UNAUTHORIZED, "send the agent token\n".into()),
        Err(error) => return storage_failed(&error),
    }
    let plug = Arc::clone(&api.plug);
    match blocking(move || plug.for_agent()).await {
        Ok(None) => text(StatusCode::OK, "none\n".into()),
        Ok(Some(agent)) => {
            use base64::Engine as _;
            let mut body = format!(
                "kind {}\naddress {}\n",
                agent.plug.kind.as_str(),
                agent.plug.address.host()
            );
            if let Some(password) = &agent.password {
                body.push_str("password-base64 ");
                body.push_str(&base64::engine::general_purpose::STANDARD.encode(password.expose()));
                body.push('\n');
            }
            text(StatusCode::OK, body)
        }
        Err(error) => storage_failed(&error),
    }
}

/// `localhost`, `127.0.0.1` or `[::1]`, with or without a port.
fn is_loopback_name(host: &str) -> bool {
    let name = match host.rsplit_once(':') {
        Some((name, port)) if !name.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => name,
        _ => host,
    };
    ["localhost", "127.0.0.1", "[::1]"]
        .iter()
        .any(|loopback| name.eq_ignore_ascii_case(loopback))
}

#[derive(Deserialize)]
struct NewAdminDto {
    username: String,
    password: String,
    #[serde(default)]
    code: Option<String>,
}

async fn create_admin(
    State(api): State<Api>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Json(request): Json<NewAdminDto>,
) -> Response {
    let admin = Arc::clone(&api.admin);
    let result = blocking(move || {
        admin.create_admin(
            peer.ip().to_canonical(),
            &NewAdmin {
                username: request.username,
                password: request.password,
                code: request.code.filter(|code| !code.trim().is_empty()),
            },
        )
    })
    .await;
    match result {
        Ok(session) => with_session(StatusCode::CREATED, &session),
        Err(error) => admin_error(&error),
    }
}

#[derive(Deserialize)]
struct LoginDto {
    username: String,
    password: String,
}

async fn login(
    State(api): State<Api>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Json(request): Json<LoginDto>,
) -> Response {
    let admin = Arc::clone(&api.admin);
    let result = blocking(move || {
        admin.login(
            peer.ip().to_canonical(),
            &request.username,
            &request.password,
        )
    })
    .await;
    match result {
        Ok(session) => with_session(StatusCode::NO_CONTENT, &session),
        Err(error) => admin_error(&error),
    }
}

/// Any JSON object: the body only proves the request isn't a form.
#[derive(Deserialize)]
struct Empty {}

async fn logout(State(api): State<Api>, headers: HeaderMap, Json(_): Json<Empty>) -> Response {
    if let Some(token) = session_token(&headers) {
        let admin = Arc::clone(&api.admin);
        if let Err(error) = blocking(move || admin.logout(&token)).await {
            return storage_failed(&error);
        }
    }
    let mut response = StatusCode::NO_CONTENT.into_response();
    response.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_static(
            "jukelight_session=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0",
        ),
    );
    response
}

#[derive(Serialize)]
struct SessionDto {
    username: String,
}

async fn session(State(api): State<Api>, headers: HeaderMap) -> Response {
    match logged_in(&api, &headers).await {
        Ok(username) => no_store(Json(SessionDto { username })),
        Err(denied) => denied.into_response(),
    }
}

#[derive(Serialize, Deserialize)]
struct PlayerDto {
    host: String,
    port: u16,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SettingsDto {
    player: Option<PlayerDto>,
    grace_minutes: u64,
    input_limit_minutes: u64,
    speaker_names: BTreeMap<String, String>,
    output_speaker: Option<String>,
}

impl From<&Settings> for SettingsDto {
    fn from(settings: &Settings) -> Self {
        Self {
            player: settings.player().map(|player| PlayerDto {
                host: player.host().to_owned(),
                port: player.port(),
            }),
            grace_minutes: settings.grace().as_secs() / 60,
            input_limit_minutes: settings.input_limit().as_secs() / 60,
            speaker_names: settings.speaker_names().clone(),
            output_speaker: settings.output_speaker().map(str::to_owned),
        }
    }
}

async fn read_settings(State(api): State<Api>, headers: HeaderMap) -> Response {
    match logged_in(&api, &headers).await {
        Ok(_) => no_store(Json(SettingsDto::from(&api.settings.current()))),
        Err(denied) => denied.into_response(),
    }
}

/// A player in a change: the port defaults to BluOS's.
#[derive(Deserialize)]
struct PlayerChangeDto {
    host: String,
    #[serde(default)]
    port: Option<u16>,
}

/// A change: a missing key keeps a setting, `null` clears the player or
/// the output speaker.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[allow(clippy::option_option)] // missing, null or a value: three cases
struct SettingsChangeDto {
    #[serde(default, deserialize_with = "present")]
    player: Option<Option<PlayerChangeDto>>,
    grace_minutes: Option<u64>,
    input_limit_minutes: Option<u64>,
    speaker_names: Option<BTreeMap<String, String>>,
    #[serde(default, deserialize_with = "present")]
    output_speaker: Option<Option<String>>,
}

/// Tells a key set to `null` (`Some(None)`) from a missing one (`None`).
#[allow(clippy::option_option)]
fn present<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

async fn change_settings(
    State(api): State<Api>,
    headers: HeaderMap,
    Json(change): Json<SettingsChangeDto>,
) -> Response {
    if let Err(denied) = logged_in(&api, &headers).await {
        return denied.into_response();
    }
    let change = SettingsChange {
        player: change.player.map(|player| {
            player.map(|player| (player.host, player.port.unwrap_or(DEFAULT_PLAYER_PORT)))
        }),
        grace_minutes: change.grace_minutes,
        input_limit_minutes: change.input_limit_minutes,
        speaker_names: change.speaker_names,
        output_speaker: change.output_speaker,
        // Music Assistant and the plug change only with their secrets,
        // through their own routes.
        music_assistant: None,
        plug: None,
    };
    let settings = Arc::clone(&api.settings);
    match blocking(move || settings.change(change)).await {
        Ok(stored) => no_store(Json(SettingsDto::from(&stored))),
        Err(ChangeError::Refused(refused)) => refused_fields(refused.fields()),
        Err(ChangeError::Storage(error)) => storage_failed(&error),
    }
}

#[derive(Serialize)]
struct PlayersDto {
    players: Vec<FoundPlayerDto>,
}

#[derive(Serialize)]
struct FoundPlayerDto {
    name: String,
    host: String,
    port: u16,
}

async fn find_players(State(api): State<Api>, headers: HeaderMap) -> Response {
    if let Err(denied) = logged_in(&api, &headers).await {
        return denied.into_response();
    }
    let players = api.discovery.discover(api.discovery_wait).await;
    no_store(Json(PlayersDto {
        players: players
            .into_iter()
            .map(|FoundPlayer { name, host, port }| FoundPlayerDto { name, host, port })
            .collect(),
    }))
}

#[derive(Serialize)]
struct ProbedDto {
    name: String,
    model: Option<String>,
}

async fn test_player(
    State(api): State<Api>,
    headers: HeaderMap,
    Json(player): Json<PlayerChangeDto>,
) -> Response {
    if let Err(denied) = logged_in(&api, &headers).await {
        return denied.into_response();
    }
    let address = match PlayerAddress::new(&player.host, player.port.unwrap_or(DEFAULT_PLAYER_PORT))
    {
        Ok(address) => address,
        Err(refused) => return refused_fields(refused.fields()),
    };
    match api.probe.probe(&address).await {
        Ok(probed) => no_store(Json(ProbedDto {
            name: probed.name,
            model: probed.model,
        })),
        Err(error) => problem(
            StatusCode::UNPROCESSABLE_ENTITY,
            match error {
                ProbeError::NoAnswer => "no-answer",
                ProbeError::NotAPlayer => "not-a-player",
            },
            &error.to_string(),
        ),
    }
}

#[derive(Serialize)]
struct MusicAssistantDto {
    address: Option<String>,
    /// `set`, `not-set` or `unreadable`; never the token.
    token: &'static str,
}

impl From<&ConnectionStatus> for MusicAssistantDto {
    fn from(status: &ConnectionStatus) -> Self {
        Self {
            address: status
                .address
                .as_ref()
                .map(|address| address.as_str().to_owned()),
            token: match status.token {
                TokenState::Set => "set",
                TokenState::NotSet => "not-set",
                TokenState::Unreadable => "unreadable",
            },
        }
    }
}

/// A connect request. The password and the token become a `Secret` as the
/// JSON is read, and the request is never logged.
#[derive(Deserialize)]
struct ConnectDto {
    address: String,
    username: Option<String>,
    #[serde(default, deserialize_with = "secret")]
    password: Option<Secret>,
    #[serde(default, deserialize_with = "secret")]
    token: Option<Secret>,
}

fn secret<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Secret>, D::Error> {
    Ok(Option::<String>::deserialize(deserializer)?
        .filter(|value| !value.trim().is_empty())
        .map(Secret::new))
}

#[derive(Serialize)]
struct ServersDto {
    servers: Vec<ServerDto>,
}

#[derive(Serialize)]
struct ServerDto {
    name: String,
    address: String,
}

async fn read_music_assistant(State(api): State<Api>, headers: HeaderMap) -> Response {
    if let Err(denied) = logged_in(&api, &headers).await {
        return denied.into_response();
    }
    let connection = Arc::clone(&api.music_assistant);
    match blocking(move || connection.status()).await {
        Ok(status) => no_store(Json(MusicAssistantDto::from(&status))),
        Err(error) => storage_failed(&error),
    }
}

async fn connect_music_assistant(
    State(api): State<Api>,
    headers: HeaderMap,
    Json(request): Json<ConnectDto>,
) -> Response {
    if let Err(denied) = logged_in(&api, &headers).await {
        return denied.into_response();
    }
    let address = match MusicAssistantAddress::new(&request.address) {
        Ok(address) => address,
        Err(refused) => return refused_fields(refused.fields()),
    };
    let credentials = match (request.token, request.username, request.password) {
        (Some(token), _, _) => Credentials::Token(token),
        (None, Some(username), Some(password)) if !username.trim().is_empty() => {
            Credentials::Login {
                username: username.trim().to_owned(),
                password,
            }
        }
        _ => {
            return problem(
                StatusCode::BAD_REQUEST,
                "missing-credentials",
                "send a username and password, or a token",
            );
        }
    };
    let result = api
        .music_assistant
        .connect(
            api.music_assistant_login.as_ref(),
            api.music_assistant_probe.as_ref(),
            &address,
            credentials,
        )
        .await;
    match result {
        Ok(status) => no_store(Json(MusicAssistantDto::from(&status))),
        Err(error) => connect_failed(&error),
    }
}

fn connect_failed(error: &ConnectError) -> Response {
    let reason = match error {
        ConnectError::Login(LoginError::NoAnswer) | ConnectError::Test(TestError::NoAnswer) => {
            "no-answer"
        }
        ConnectError::Login(LoginError::NotMusicAssistant)
        | ConnectError::Test(TestError::NotMusicAssistant) => "not-music-assistant",
        ConnectError::Login(LoginError::WrongCredentials) => "wrong-credentials",
        ConnectError::Login(LoginError::NotAllowed) => "not-allowed",
        ConnectError::Test(TestError::TokenRefused) => "token-refused",
        ConnectError::Overtaken => {
            return problem(StatusCode::CONFLICT, "overtaken", &error.to_string());
        }
        ConnectError::Storage(ChangeError::Storage(error)) => return storage_failed(error),
        ConnectError::Storage(ChangeError::Refused(refused)) => {
            return refused_fields(refused.fields());
        }
    };
    problem(StatusCode::UNPROCESSABLE_ENTITY, reason, &error.to_string())
}

async fn disconnect_music_assistant(State(api): State<Api>, headers: HeaderMap) -> Response {
    if !sends_json(&headers) {
        return StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response();
    }
    if let Err(denied) = logged_in(&api, &headers).await {
        return denied.into_response();
    }
    let connection = Arc::clone(&api.music_assistant);
    match blocking(move || connection.remove()).await {
        Ok(status) => no_store(Json(MusicAssistantDto::from(&status))),
        Err(ChangeError::Storage(error)) => storage_failed(&error),
        Err(ChangeError::Refused(refused)) => refused_fields(refused.fields()),
    }
}

async fn find_music_assistant_servers(State(api): State<Api>, headers: HeaderMap) -> Response {
    if let Err(denied) = logged_in(&api, &headers).await {
        return denied.into_response();
    }
    let servers = api
        .music_assistant_discovery
        .discover(api.discovery_wait)
        .await;
    no_store(Json(ServersDto {
        servers: servers
            .into_iter()
            .map(|server| ServerDto {
                name: server.name,
                address: server.address.as_str().to_owned(),
            })
            .collect(),
    }))
}

/// Why an admin request is refused before it starts.
enum Denied {
    NotLoggedIn,
    Storage(StorageError),
}

impl IntoResponse for Denied {
    fn into_response(self) -> Response {
        match self {
            Self::NotLoggedIn => problem(StatusCode::UNAUTHORIZED, "not-logged-in", "log in first"),
            Self::Storage(error) => storage_failed(&error),
        }
    }
}

/// The admin's username, or why the request is refused.
async fn logged_in(api: &Api, headers: &HeaderMap) -> Result<String, Denied> {
    let token = session_token(headers).ok_or(Denied::NotLoggedIn)?;
    let admin = Arc::clone(&api.admin);
    match blocking(move || admin.check(&token)).await {
        Ok(Some(username)) => Ok(username),
        Ok(None) => Err(Denied::NotLoggedIn),
        Err(error) => Err(Denied::Storage(error)),
    }
}

fn session_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .find_map(|pair| {
            let (name, value) = pair.trim().split_once('=')?;
            (name == COOKIE && !value.is_empty()).then(|| value.to_owned())
        })
}

fn with_session(status: StatusCode, session: &Session) -> Response {
    let cookie = format!(
        "{COOKIE}={}; HttpOnly; SameSite=Strict; Path=/; Max-Age={COOKIE_MAX_AGE}",
        session.token
    );
    let mut response = status.into_response();
    if let Ok(value) = HeaderValue::from_str(&cookie) {
        response.headers_mut().insert(header::SET_COOKIE, value);
    }
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

#[derive(Serialize)]
struct ProblemDto<'a> {
    reason: &'a str,
    error: &'a str,
}

fn problem(status: StatusCode, reason: &str, error: &str) -> Response {
    (status, no_store(Json(ProblemDto { reason, error }))).into_response()
}

fn admin_error(error: &AdminError) -> Response {
    let (status, reason) = match error {
        AdminError::AdminExists => (StatusCode::CONFLICT, "admin-exists"),
        AdminError::InvalidUsername => (StatusCode::BAD_REQUEST, "invalid-username"),
        AdminError::ShortPassword => (StatusCode::BAD_REQUEST, "short-password"),
        AdminError::WrongCode => (StatusCode::FORBIDDEN, "wrong-code"),
        AdminError::SetupClosed => (StatusCode::FORBIDDEN, "setup-closed"),
        AdminError::WrongCredentials => (StatusCode::UNAUTHORIZED, "wrong-credentials"),
        AdminError::TooManyAttempts => (StatusCode::TOO_MANY_REQUESTS, "too-many-attempts"),
        AdminError::Storage(error) => return storage_failed(error),
    };
    problem(status, reason, &error.to_string())
}

#[derive(Serialize)]
struct FieldErrorDto {
    field: &'static str,
    message: String,
}

#[derive(Serialize)]
struct FieldErrorsDto {
    errors: Vec<FieldErrorDto>,
}

fn refused_fields(fields: &[RefusedField]) -> Response {
    let errors = fields
        .iter()
        .map(|refused| FieldErrorDto {
            field: match refused.field {
                SettingField::PlayerAddress => "player.host",
                SettingField::PlayerPort => "player.port",
                SettingField::Grace => "graceMinutes",
                SettingField::InputLimit => "inputLimitMinutes",
                SettingField::SpeakerNames => "speakerNames",
                SettingField::OutputSpeaker => "outputSpeaker",
                SettingField::MusicAssistantAddress | SettingField::PlugAddress => "address",
            },
            message: refused.reason.clone(),
        })
        .collect();
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        no_store(Json(FieldErrorsDto { errors })),
    )
        .into_response()
}

fn storage_failed(error: &StorageError) -> Response {
    tracing::error!(%error, "admin request failed");
    problem(
        StatusCode::INTERNAL_SERVER_ERROR,
        "storage",
        "Jukelight couldn't read or store its data",
    )
}

/// Answers that hold a code, a session or settings are never cached.
fn no_store(body: impl IntoResponse) -> Response {
    let mut response = body.into_response();
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

/// Database calls and password hashing run off the async threads.
async fn blocking<T: Send + 'static, E: From<StorageError> + Send + 'static>(
    work: impl FnOnce() -> Result<T, E> + Send + 'static,
) -> Result<T, E> {
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or_else(|error| Err(StorageError(error.to_string()).into()))
}
