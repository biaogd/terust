-- Local navigation only. Do not duplicate connection details or terminal data.
CREATE TABLE IF NOT EXISTS recent_connections (
    id INTEGER PRIMARY KEY,
    host_id INTEGER NOT NULL UNIQUE REFERENCES hosts(id) ON DELETE CASCADE,
    ubuntu INTEGER NOT NULL DEFAULT 0
);
