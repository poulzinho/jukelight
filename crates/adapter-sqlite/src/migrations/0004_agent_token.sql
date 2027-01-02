-- The display agent's one token, by its SHA-256 hash: the token itself is
-- shown once, when the admin creates it, and never stored.
CREATE TABLE agent_token (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    token_hash TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL
);
