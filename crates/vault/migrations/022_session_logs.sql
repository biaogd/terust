-- A session keeps its ID until it closes, even across a user-initiated clear.
CREATE TABLE IF NOT EXISTS session_logs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    created INTEGER NOT NULL DEFAULT (unixepoch()),
    ended INTEGER,
    kind TEXT NOT NULL,
    event TEXT NOT NULL,
    metadata BLOB,
    transcript BLOB
);
-- Old events had no session identifier: pairing them could mix different tabs.
INSERT INTO session_logs(created, ended, kind, event)
SELECT created, created, kind, event FROM connection_events ORDER BY id;
DROP TABLE connection_events;
