-- Local UI choices and device paths are deliberately outside sync snapshots.
CREATE TABLE IF NOT EXISTS desktop_preferences (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    preferences TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS connection_events (
    id INTEGER PRIMARY KEY,
    created INTEGER NOT NULL DEFAULT (unixepoch()),
    kind TEXT NOT NULL,
    event TEXT NOT NULL
);
