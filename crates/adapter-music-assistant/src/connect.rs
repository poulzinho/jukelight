//! Connecting to Music Assistant (spec: session-music-assistant, "Logging
//! in to create a token" and "Testing a connection"): recognise the server
//! by `/info`, log in once to create a long-lived token, and check a token
//! with `providers`. No value sent ever reaches an error or a log line.

use std::time::Duration;

use futures::FutureExt;
use futures::future::BoxFuture;
use jukelight_application::{
    LoginError, MusicAssistantLogin, MusicAssistantProbe, Secret, ServerInfo, TestError,
};
use jukelight_domain::MusicAssistantAddress;
use reqwest::StatusCode;
use serde::Deserialize;
use serde_json::json;

/// The name of the token Jukelight creates, as Music Assistant lists it.
pub const TOKEN_NAME: &str = "Jukelight";

/// Talks to Music Assistant for the admin app. Follows no redirects, so a
/// password or token goes only to the address the admin chose.
#[derive(Debug, Clone)]
pub struct MusicAssistantClient {
    client: reqwest::Client,
}

/// What went wrong with one request, without any value in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Failure {
    NoAnswer,
    NotMusicAssistant,
    Status(StatusCode),
}

/// A body that couldn't be read: no answer when it timed out, otherwise
/// not what Music Assistant sends.
fn body_failure(error: &reqwest::Error) -> Failure {
    if error.is_timeout() {
        Failure::NoAnswer
    } else {
        Failure::NotMusicAssistant
    }
}

#[derive(Deserialize)]
struct Info {
    server_version: String,
}

#[derive(Deserialize)]
struct LoginAnswer {
    token: String,
}

impl MusicAssistantClient {
    /// How long each request may take.
    pub const TIMEOUT: Duration = Duration::from_secs(5);

    pub fn new() -> Self {
        Self::with_timeout(Self::TIMEOUT)
    }

    pub fn with_timeout(timeout: Duration) -> Self {
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(timeout)
            .build()
            .unwrap_or_default();
        Self { client }
    }

    /// `/info`: the server's version, which only Music Assistant answers.
    async fn info(client: &reqwest::Client, base: &str) -> Result<ServerInfo, Failure> {
        let response = client
            .get(format!("{base}/info"))
            .send()
            .await
            .map_err(|_| Failure::NoAnswer)?;
        if response.status() != StatusCode::OK {
            return Err(Failure::NotMusicAssistant);
        }
        let info: Info = response
            .json()
            .await
            .map_err(|error| body_failure(&error))?;
        Ok(ServerInfo {
            version: info.server_version,
        })
    }

    async fn login(
        client: &reqwest::Client,
        base: &str,
        username: &str,
        password: &Secret,
    ) -> Result<Secret, Failure> {
        let body = json!({"credentials": {"username": username, "password": password.expose()}});
        let response = client
            .post(format!("{base}/auth/login"))
            .json(&body)
            .send()
            .await
            .map_err(|_| Failure::NoAnswer)?;
        drop(body);
        match response.status() {
            StatusCode::OK => {
                let answer: LoginAnswer = response
                    .json()
                    .await
                    .map_err(|error| body_failure(&error))?;
                Ok(Secret::new(answer.token))
            }
            status => Err(Failure::Status(status)),
        }
    }

    /// One command with a bearer token; the JSON answer.
    async fn command(
        client: &reqwest::Client,
        base: &str,
        token: &Secret,
        command: serde_json::Value,
    ) -> Result<serde_json::Value, Failure> {
        let response = client
            .post(format!("{base}/api"))
            .bearer_auth(token.expose())
            .json(&command)
            .send()
            .await
            .map_err(|_| Failure::NoAnswer)?;
        match response.status() {
            StatusCode::OK => response.json().await.map_err(|error| body_failure(&error)),
            status => Err(Failure::Status(status)),
        }
    }
}

impl Default for MusicAssistantClient {
    fn default() -> Self {
        Self::new()
    }
}

impl MusicAssistantLogin for MusicAssistantClient {
    fn create_token(
        &self,
        address: &MusicAssistantAddress,
        username: &str,
        password: &Secret,
    ) -> BoxFuture<'static, Result<Secret, LoginError>> {
        let client = self.client.clone();
        let base = address.as_str().to_owned();
        let username = username.to_owned();
        let password = password.clone();
        async move {
            let result = async {
                Self::info(&client, &base)
                    .await
                    .map_err(|failure| match failure {
                        Failure::NoAnswer => LoginError::NoAnswer,
                        _ => LoginError::NotMusicAssistant,
                    })?;
                let session = Self::login(&client, &base, &username, &password)
                    .await
                    .map_err(|failure| match failure {
                        Failure::NoAnswer => LoginError::NoAnswer,
                        Failure::Status(StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) => {
                            LoginError::WrongCredentials
                        }
                        _ => LoginError::NotMusicAssistant,
                    })?;
                drop(password);
                let created = Self::command(
                    &client,
                    &base,
                    &session,
                    json!({"command": "auth/token/create", "args": {"name": TOKEN_NAME}}),
                )
                .await
                .map_err(|failure| match failure {
                    Failure::NoAnswer => LoginError::NoAnswer,
                    Failure::Status(StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) => {
                        LoginError::NotAllowed
                    }
                    _ => LoginError::NotMusicAssistant,
                })?;
                created
                    .as_str()
                    .filter(|token| !token.is_empty())
                    .map(Secret::new)
                    .ok_or(LoginError::NotMusicAssistant)
            }
            .await;
            if let Err(error) = &result {
                tracing::warn!(%error, "Music Assistant login failed");
            }
            result
        }
        .boxed()
    }
}

impl MusicAssistantProbe for MusicAssistantClient {
    fn test(
        &self,
        address: &MusicAssistantAddress,
        token: &Secret,
    ) -> BoxFuture<'static, Result<ServerInfo, TestError>> {
        let client = self.client.clone();
        let base = address.as_str().to_owned();
        let token = token.clone();
        async move {
            let info = Self::info(&client, &base)
                .await
                .map_err(|failure| match failure {
                    Failure::NoAnswer => TestError::NoAnswer,
                    _ => TestError::NotMusicAssistant,
                })?;
            Self::command(&client, &base, &token, json!({"command": "providers"}))
                .await
                .map_err(|failure| match failure {
                    Failure::NoAnswer => TestError::NoAnswer,
                    Failure::Status(StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) => {
                        TestError::TokenRefused
                    }
                    _ => TestError::NotMusicAssistant,
                })?;
            Ok(info)
        }
        .boxed()
    }
}
