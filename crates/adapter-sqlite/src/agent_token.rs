//! The display agent's token, by its hash.

use jukelight_application::{AgentTokenRepository, StorageError, StoredAgentToken};
use jukelight_domain::Timestamp;
use rusqlite::{OptionalExtension, params};

use crate::{Database, storage};

impl AgentTokenRepository for Database {
    fn agent_token(&self) -> Result<Option<StoredAgentToken>, StorageError> {
        self.connection()
            .query_row(
                "SELECT token_hash, created_at_ms FROM agent_token WHERE id = 1",
                [],
                |row| {
                    Ok(StoredAgentToken {
                        hash: row.get(0)?,
                        created_at: Timestamp::from_millis(
                            row.get::<_, i64>(1)?.try_into().unwrap_or(0),
                        ),
                    })
                },
            )
            .optional()
            .map_err(storage)
    }

    fn replace_agent_token(&self, token: &StoredAgentToken) -> Result<(), StorageError> {
        let created_at = i64::try_from(token.created_at.as_millis()).map_err(storage)?;
        self.connection()
            .execute(
                "INSERT INTO agent_token (id, token_hash, created_at_ms) VALUES (1, ?1, ?2) \
                 ON CONFLICT (id) DO UPDATE SET token_hash = excluded.token_hash, \
                 created_at_ms = excluded.created_at_ms",
                params![token.hash, created_at],
            )
            .map_err(storage)?;
        Ok(())
    }
}
