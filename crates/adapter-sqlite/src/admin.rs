use jukelight_application::{AdminAccount, AdminRepository, StorageError};
use jukelight_domain::Timestamp;
use rusqlite::{OptionalExtension, params};

use crate::{Database, storage};

impl AdminRepository for Database {
    fn admin(&self) -> Result<Option<AdminAccount>, StorageError> {
        self.connection()
            .query_row(
                "SELECT username, password_hash FROM admin WHERE id = 1",
                [],
                |row| {
                    Ok(AdminAccount {
                        username: row.get(0)?,
                        password_hash: row.get(1)?,
                    })
                },
            )
            .optional()
            .map_err(storage)
    }

    fn create_admin(&self, account: &AdminAccount) -> Result<bool, StorageError> {
        let inserted = self
            .connection()
            .execute(
                "INSERT INTO admin (id, username, password_hash) VALUES (1, ?1, ?2) \
                 ON CONFLICT (id) DO NOTHING",
                params![account.username, account.password_hash],
            )
            .map_err(storage)?;
        Ok(inserted == 1)
    }

    fn remove_admin(&self) -> Result<(), StorageError> {
        let mut connection = self.connection();
        let transaction = connection.transaction().map_err(storage)?;
        transaction
            .execute("DELETE FROM sessions", [])
            .map_err(storage)?;
        transaction
            .execute("DELETE FROM admin", [])
            .map_err(storage)?;
        transaction.commit().map_err(storage)
    }

    fn add_session(&self, token_hash: &str, expires_at: Timestamp) -> Result<(), StorageError> {
        // Expired sessions go when a new one starts, so the table stays small.
        let connection = self.connection();
        connection
            .execute(
                "DELETE FROM sessions WHERE expires_at_ms < ?1",
                params![millis(started_at(expires_at))],
            )
            .map_err(storage)?;
        connection
            .execute(
                "INSERT INTO sessions (token_hash, expires_at_ms) VALUES (?1, ?2)",
                params![token_hash, millis(expires_at)],
            )
            .map_err(storage)?;
        Ok(())
    }

    fn session_expiry(&self, token_hash: &str) -> Result<Option<Timestamp>, StorageError> {
        self.connection()
            .query_row(
                "SELECT expires_at_ms FROM sessions WHERE token_hash = ?1",
                params![token_hash],
                |row| row.get::<_, i64>(0),
            )
            .optional()
            .map(|expiry| expiry.map(|ms| Timestamp::from_millis(u64::try_from(ms).unwrap_or(0))))
            .map_err(storage)
    }

    fn remove_session(&self, token_hash: &str) -> Result<(), StorageError> {
        self.connection()
            .execute(
                "DELETE FROM sessions WHERE token_hash = ?1",
                params![token_hash],
            )
            .map_err(storage)?;
        Ok(())
    }
}

/// When a new session started: sessions last 30 days, so a session whose
/// expiry is before then has expired.
fn started_at(expires_at: Timestamp) -> Timestamp {
    Timestamp::from_millis(expires_at.as_millis().saturating_sub(SESSION_MILLIS))
}

const SESSION_MILLIS: u64 = 30 * 24 * 60 * 60 * 1000;

fn millis(at: Timestamp) -> i64 {
    i64::try_from(at.as_millis()).unwrap_or(i64::MAX)
}
