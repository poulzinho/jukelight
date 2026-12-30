-- Secrets Jukelight sends to other services, encrypted with AES-256-GCM:
-- a fresh nonce for each stored value, the version of the key that
-- encrypted it, and the name bound to the value as associated data. The
-- key is never stored here.
CREATE TABLE secrets (
    name TEXT PRIMARY KEY,
    key_version INTEGER NOT NULL,
    nonce BLOB NOT NULL,
    ciphertext BLOB NOT NULL,
    updated_at INTEGER NOT NULL DEFAULT (unixepoch())
);
