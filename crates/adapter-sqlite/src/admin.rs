use jukelight_application::{
    AdminAccount, AdminRepository, AdminSession, NewSession, StorageError,
};
use jukelight_domain::Timestamp;
use rusqlite::{Connection, OptionalExtension, params};

use crate::{Database, storage};

impl AdminRepository for Database {
    fn admin(&self) -> Result<Option<AdminAccount>, StorageError> {
        self.connection()
            .query_row(
                "SELECT account_id, username, password_hash FROM admin WHERE id = 1",
                [],
                |row| {
                    Ok(AdminAccount {
                        id: row.get(0)?,
                        username: row.get(1)?,
                        password_hash: row.get(2)?,
                    })
                },
            )
            .optional()
            .map_err(storage)
    }

    fn create_admin(
        &self,
        account: &AdminAccount,
        session: &NewSession,
    ) -> Result<bool, StorageError> {
        let mut connection = self.connection();
        let transaction = connection.transaction().map_err(storage)?;
        let inserted = transaction
            .execute(
                "INSERT INTO admin (id, account_id, username, password_hash) \
                 VALUES (1, ?1, ?2, ?3) ON CONFLICT (id) DO NOTHING",
                params![account.id, account.username, account.password_hash],
            )
            .map_err(storage)?;
        if inserted != 1 {
            return Ok(false);
        }
        insert_session(&transaction, &account.id, session)?;
        transaction.commit().map_err(storage)?;
        Ok(true)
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

    fn add_session(&self, account_id: &str, session: &NewSession) -> Result<bool, StorageError> {
        insert_session(&self.connection(), account_id, session)
    }

    fn session(&self, token_hash: &str) -> Result<Option<AdminSession>, StorageError> {
        self.connection()
            .query_row(
                "SELECT admin.username, sessions.expires_at_ms FROM sessions \
                 JOIN admin ON admin.account_id = sessions.account_id \
                 WHERE sessions.token_hash = ?1",
                params![token_hash],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)),
            )
            .optional()
            .map(|found| {
                found.map(|(username, ms)| AdminSession {
                    username,
                    expires_at: Timestamp::from_millis(u64::try_from(ms).unwrap_or(0)),
                })
            })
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

/// Stores the session only while the admin `account_id` exists, in one
/// statement, so a removal can't come between the check and the insert.
/// Expired sessions go when a new one starts, so the table stays small.
fn insert_session(
    connection: &Connection,
    account_id: &str,
    session: &NewSession,
) -> Result<bool, StorageError> {
    connection
        .execute(
            "DELETE FROM sessions WHERE expires_at_ms < ?1",
            params![millis(started_at(session.expires_at))],
        )
        .map_err(storage)?;
    let inserted = connection
        .execute(
            "INSERT INTO sessions (token_hash, account_id, expires_at_ms) \
             SELECT ?1, account_id, ?2 FROM admin WHERE account_id = ?3",
            params![session.token_hash, millis(session.expires_at), account_id],
        )
        .map_err(storage)?;
    Ok(inserted == 1)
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
