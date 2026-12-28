-- The one admin, and sessions by the SHA-256 of their token. Each session
-- names the admin that started it (account_id, random for each admin), so a
-- session of a removed admin never works for the next one.
CREATE TABLE admin (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    account_id TEXT NOT NULL UNIQUE,
    username TEXT NOT NULL,
    password_hash TEXT NOT NULL,
    created_at INTEGER NOT NULL DEFAULT (unixepoch())
);

CREATE TABLE sessions (
    token_hash TEXT PRIMARY KEY,
    account_id TEXT NOT NULL,
    expires_at_ms INTEGER NOT NULL
);
