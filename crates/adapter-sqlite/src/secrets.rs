//! Secrets encrypted with AES-256-GCM (spec: secrets). The key lives
//! outside the database; the app loads it before opening the database.

use std::sync::Arc;

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use jukelight_application::{
    Secret, SecretName, SecretStore, SecretValue, SettingsWithSecret, StorageError,
};
use jukelight_domain::Settings;
use rusqlite::{OptionalExtension, params};
use zeroize::Zeroizing;

use crate::{Database, storage};

/// The only key version so far; stored with each value, so a later key
/// change can tell old values from new ones.
const KEY_VERSION: i64 = 1;
/// AES-GCM's nonce: 96 bits.
const NONCE_BYTES: usize = 12;
/// Prefixed to the secret's key as associated data.
const AAD_PREFIX: &[u8] = b"jukelight-secret-v1\0";

/// The 256-bit key that encrypts the secrets. Never printed, and cleared
/// from memory when dropped.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretKey(Zeroizing<[u8; 32]>);

impl SecretKey {
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(Zeroizing::new(bytes))
    }

    /// A new random key from the operating system.
    pub fn generate() -> Result<Self, getrandom::Error> {
        let mut bytes = Zeroizing::new([0u8; 32]);
        getrandom::fill(bytes.as_mut())?;
        Ok(Self(bytes))
    }

    /// The raw bytes, to write them to the key file.
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl std::fmt::Debug for SecretKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SecretKey([redacted])")
    }
}

/// The secret store in the database, encrypting with `key`.
pub struct EncryptedSecrets {
    database: Arc<Database>,
    cipher: Aes256Gcm,
}

impl EncryptedSecrets {
    pub fn new(database: Arc<Database>, key: &SecretKey) -> Self {
        Self {
            database,
            cipher: Aes256Gcm::new(key.as_bytes().into()),
        }
    }

    fn seal(&self, key: &str, value: &str) -> Result<([u8; NONCE_BYTES], Vec<u8>), StorageError> {
        let mut nonce = [0u8; NONCE_BYTES];
        getrandom::fill(&mut nonce).map_err(storage)?;
        let aad = associated_data(key);
        let ciphertext = self
            .cipher
            .encrypt(
                &Nonce::from(nonce),
                Payload {
                    msg: value.as_bytes(),
                    aad: &aad,
                },
            )
            .map_err(|_| StorageError("cannot encrypt a secret".into()))?;
        Ok((nonce, ciphertext))
    }

    /// The value, or `None` when it can't be decrypted with this key.
    fn open(&self, key: &str, nonce: &[u8], ciphertext: &[u8]) -> Option<Secret> {
        let nonce: [u8; NONCE_BYTES] = nonce.try_into().ok()?;
        let aad = associated_data(key);
        let plain = Zeroizing::new(
            self.cipher
                .decrypt(
                    &Nonce::from(nonce),
                    Payload {
                        msg: ciphertext,
                        aad: &aad,
                    },
                )
                .ok()?,
        );
        std::str::from_utf8(&plain).ok().map(Secret::new)
    }
}

impl std::fmt::Debug for EncryptedSecrets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EncryptedSecrets").finish_non_exhaustive()
    }
}

impl SecretStore for EncryptedSecrets {
    fn get(&self, name: SecretName) -> Result<SecretValue, StorageError> {
        let row: Option<(i64, Vec<u8>, Vec<u8>)> = self
            .database
            .connection()
            .query_row(
                "SELECT key_version, nonce, ciphertext FROM secrets WHERE name = ?1",
                [name.key()],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()
            .map_err(storage)?;
        let Some((version, nonce, ciphertext)) = row else {
            return Ok(SecretValue::NotSet);
        };
        if version != KEY_VERSION {
            return Ok(SecretValue::Unreadable);
        }
        Ok(self
            .open(name.key(), &nonce, &ciphertext)
            .map_or(SecretValue::Unreadable, SecretValue::Set))
    }

    fn put(&self, name: SecretName, secret: &Secret) -> Result<(), StorageError> {
        let sealed = self.seal(name.key(), secret.expose())?;
        write_secret(&self.database.connection(), name, Some(&sealed))
    }

    fn remove(&self, name: SecretName) -> Result<(), StorageError> {
        write_secret(&self.database.connection(), name, None)
    }
}

impl SettingsWithSecret for EncryptedSecrets {
    fn save_with_secret(
        &self,
        settings: &Settings,
        name: SecretName,
        secret: Option<&Secret>,
    ) -> Result<(), StorageError> {
        let sealed = secret
            .map(|secret| self.seal(name.key(), secret.expose()))
            .transpose()?;
        let mut connection = self.database.connection();
        let transaction = connection.transaction().map_err(storage)?;
        crate::settings::write_settings(&transaction, settings)?;
        write_secret(&transaction, name, sealed.as_ref())?;
        transaction.commit().map_err(storage)
    }
}

/// Stores a sealed value under `name`, or removes it.
fn write_secret(
    connection: &rusqlite::Connection,
    name: SecretName,
    sealed: Option<&([u8; NONCE_BYTES], Vec<u8>)>,
) -> Result<(), StorageError> {
    match sealed {
        Some((nonce, ciphertext)) => connection.execute(
            "INSERT INTO secrets (name, key_version, nonce, ciphertext, updated_at) \
             VALUES (?1, ?2, ?3, ?4, unixepoch()) \
             ON CONFLICT (name) DO UPDATE SET key_version = excluded.key_version, \
             nonce = excluded.nonce, ciphertext = excluded.ciphertext, \
             updated_at = excluded.updated_at",
            params![name.key(), KEY_VERSION, nonce.as_slice(), ciphertext],
        ),
        None => connection.execute("DELETE FROM secrets WHERE name = ?1", [name.key()]),
    }
    .map_err(storage)?;
    Ok(())
}

fn associated_data(key: &str) -> Vec<u8> {
    [AAD_PREFIX, key.as_bytes()].concat()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    /// Spec: "A value moved to another name". Only one name exists so far,
    /// so the value is sealed for another key here and stored under the
    /// Music Assistant token's.
    #[test]
    fn a_value_moved_to_another_name_is_unreadable() {
        let folder = tempfile::tempdir().unwrap();
        let secrets = EncryptedSecrets::new(
            Arc::new(Database::open(folder.path()).unwrap()),
            &SecretKey::from_bytes([7; 32]),
        );
        let (nonce, ciphertext) = secrets.seal("smart-plug/token", "example-token").unwrap();
        secrets
            .database
            .connection()
            .execute(
                "INSERT INTO secrets (name, key_version, nonce, ciphertext) VALUES (?1, 1, ?2, ?3)",
                params![
                    SecretName::MusicAssistantToken.key(),
                    nonce.as_slice(),
                    ciphertext
                ],
            )
            .unwrap();
        assert_eq!(
            secrets.get(SecretName::MusicAssistantToken).unwrap(),
            SecretValue::Unreadable
        );
        assert!(
            secrets
                .open("smart-plug/token", &nonce, &ciphertext)
                .is_some()
        );
    }
}
