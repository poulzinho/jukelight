//! Shelly adapter: tests a Shelly plug's address through `GET /shelly`,
//! which a Shelly answers without a password (spec: plug, "Testing a
//! plug"). Jukelight never switches the plug; the display agent does.

use std::time::Duration;

use futures::FutureExt;
use futures::future::BoxFuture;
use jukelight_application::{PlugProbe, PlugProbeError, ProbedPlug};
use jukelight_domain::PlugAddress;
use reqwest::StatusCode;
use serde::Deserialize;

/// The parts of `/shelly` the test reads. Generation 1 has no `gen`.
#[derive(Deserialize)]
struct Shelly {
    #[serde(rename = "gen")]
    generation: Option<u32>,
    model: Option<String>,
    auth_en: Option<bool>,
    /// Generation 1 names its model `type` and its authentication `auth`.
    #[serde(rename = "type")]
    kind: Option<String>,
    auth: Option<bool>,
}

/// Tests plugs over HTTP, following no redirects.
#[derive(Debug, Clone)]
pub struct ShellyProbe {
    port: u16,
    timeout: Duration,
}

impl ShellyProbe {
    /// How long a test may take.
    pub const TIMEOUT: Duration = Duration::from_secs(5);

    pub fn new() -> Self {
        Self::with_port(80)
    }

    /// A probe for plugs on another port: for tests.
    pub fn with_port(port: u16) -> Self {
        Self {
            port,
            timeout: Self::TIMEOUT,
        }
    }

    #[must_use]
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// `http://<host>:<port>/shelly`, an IPv6 address in brackets.
    pub fn url(&self, address: &PlugAddress) -> String {
        let host = address.host();
        if host.contains(':') {
            format!("http://[{host}]:{}/shelly", self.port)
        } else {
            format!("http://{host}:{}/shelly", self.port)
        }
    }
}

impl Default for ShellyProbe {
    fn default() -> Self {
        Self::new()
    }
}

impl PlugProbe for ShellyProbe {
    fn test(
        &self,
        address: &PlugAddress,
    ) -> BoxFuture<'static, Result<ProbedPlug, PlugProbeError>> {
        let url = self.url(address);
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(self.timeout)
            .build()
            .unwrap_or_default();
        async move {
            let response = client
                .get(url)
                .send()
                .await
                .map_err(|_| PlugProbeError::NoAnswer)?;
            if response.status() != StatusCode::OK {
                return Err(PlugProbeError::NotAShelly);
            }
            let shelly: Shelly = response.json().await.map_err(|error| {
                if error.is_timeout() {
                    PlugProbeError::NoAnswer
                } else {
                    PlugProbeError::NotAShelly
                }
            })?;
            match (shelly.generation, shelly.model) {
                (Some(generation), Some(model)) if generation >= 2 => Ok(ProbedPlug {
                    generation,
                    model,
                    authentication: shelly.auth_en.unwrap_or(false),
                }),
                (None, _) if shelly.kind.is_some() && shelly.auth.is_some() => {
                    Err(PlugProbeError::ShellyGen1)
                }
                _ => Err(PlugProbeError::NotAShelly),
            }
        }
        .boxed()
    }
}
