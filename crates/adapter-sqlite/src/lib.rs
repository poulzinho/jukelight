//! SQLite adapter: keeps Jukelight's settings, the admin account and its
//! sessions, and the encrypted secrets in one database file in the data folder. Migrations are numbered SQL scripts, applied in order, with
//! SQLite's `user_version` as the schema version.

mod admin;
mod agent_token;
mod secrets;
mod settings;

pub use secrets::{EncryptedSecrets, SecretKey};

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use jukelight_application::StorageError;
use rusqlite::Connection;

/// The database's file name in the data folder.
pub const DATABASE_FILE: &str = "jukelight.db";

/// Each migration in order; the schema version is the number applied.
const MIGRATIONS: &[&str] = &[
    include_str!("migrations/0001_settings.sql"),
    include_str!("migrations/0002_admin.sql"),
    include_str!("migrations/0003_secrets.sql"),
    include_str!("migrations/0004_agent_token.sql"),
];

/// Jukelight's database. One connection, used by one call at a time: a
/// handful of queries per admin action needs no pool.
pub struct Database {
    connection: Mutex<Connection>,
}

#[derive(Debug, thiserror::Error)]
pub enum OpenError {
    #[error("cannot use the data folder {}: {reason}", folder.display())]
    Folder { folder: PathBuf, reason: String },
    #[error("cannot open the database: {0}")]
    Database(#[from] rusqlite::Error),
}

impl Database {
    /// Opens or creates the database in `folder`, which must exist and be
    /// writable, and brings its schema up to date.
    pub fn open(folder: &Path) -> Result<Self, OpenError> {
        check_folder(folder)?;
        let mut connection = Connection::open(folder.join(DATABASE_FILE))?;
        connection.pragma_update(None, "journal_mode", "WAL")?;
        connection.pragma_update(None, "foreign_keys", true)?;
        migrate(&mut connection)?;
        Ok(Self {
            connection: Mutex::new(connection),
        })
    }

    /// The number of migrations applied.
    pub fn schema_version(&self) -> Result<u32, StorageError> {
        self.connection()
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .map_err(storage)
    }

    fn connection(&self) -> MutexGuard<'_, Connection> {
        self.connection
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

/// A missing or read-only folder, said plainly, before SQLite reports it
/// as "unable to open database file".
impl std::fmt::Debug for Database {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Database").finish_non_exhaustive()
    }
}

fn check_folder(folder: &Path) -> Result<(), OpenError> {
    let fail = |reason: String| OpenError::Folder {
        folder: folder.to_owned(),
        reason,
    };
    if !folder.is_dir() {
        return Err(fail("it doesn't exist or isn't a folder".into()));
    }
    // A new file of our own: never one that already exists.
    for attempt in 0..100u32 {
        let probe = folder.join(format!(
            ".jukelight-write-test-{}-{attempt}",
            std::process::id()
        ));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&probe)
        {
            Ok(file) => {
                drop(file);
                let _ = std::fs::remove_file(probe);
                return Ok(());
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(fail(format!("it isn't writable ({error})"))),
        }
    }
    Err(fail(
        "it isn't writable (no free name for a test file)".into(),
    ))
}

fn migrate(connection: &mut Connection) -> rusqlite::Result<()> {
    let applied: u32 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    for (version, script) in (1u32..).zip(MIGRATIONS).skip_while(|(v, _)| *v <= applied) {
        let transaction = connection.transaction()?;
        transaction.execute_batch(script)?;
        transaction.pragma_update(None, "user_version", version)?;
        transaction.commit()?;
    }
    Ok(())
}

fn storage(error: impl std::fmt::Display) -> StorageError {
    StorageError(error.to_string())
}
