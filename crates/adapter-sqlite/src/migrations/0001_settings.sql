-- The settings, as one JSON document in one row, with the document's own
-- version so it can change shape without a new table.
CREATE TABLE settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    version INTEGER NOT NULL,
    document TEXT NOT NULL
);
