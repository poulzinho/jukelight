-- The display agent's one token, by its SHA-256 hash. Jukelight shows the
-- token once, when the admin creates it, and stores only its hash.
CREATE TABLE agent_token (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    token_hash TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL
);
