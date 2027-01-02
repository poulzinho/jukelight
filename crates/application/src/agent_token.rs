//! The display agent's token (spec: plug, "The agent token"): 32 random
//! bytes in hex. Jukelight shows it once, when the admin creates it, and
//! stores only its SHA-256 hash.

use std::sync::Arc;

use jukelight_domain::Timestamp;

use crate::admin::{random_hex, token_hash};
use crate::{AgentTokenRepository, Clock, Secret, StorageError, StoredAgentToken};

pub struct AgentTokens {
    repository: Arc<dyn AgentTokenRepository>,
    clock: Arc<dyn Clock>,
}

impl AgentTokens {
    pub fn new(repository: Arc<dyn AgentTokenRepository>, clock: Arc<dyn Clock>) -> Self {
        Self { repository, clock }
    }

    /// A new token, replacing any earlier one. This is the only time anyone
    /// sees the token.
    pub fn create(&self) -> Result<(Secret, Timestamp), StorageError> {
        let token = Secret::new(random_hex::<32>()?);
        let created_at = self.clock.now();
        self.repository.replace_agent_token(&StoredAgentToken {
            hash: token_hash(token.expose()),
            created_at,
        })?;
        Ok((token, created_at))
    }

    /// Whether `token` is the current agent token.
    pub fn check(&self, token: &str) -> Result<bool, StorageError> {
        Ok(self
            .repository
            .agent_token()?
            .is_some_and(|stored| stored.hash == token_hash(token)))
    }

    /// When the current token was created, if there is one.
    pub fn status(&self) -> Result<Option<Timestamp>, StorageError> {
        Ok(self
            .repository
            .agent_token()?
            .map(|stored| stored.created_at))
    }
}
