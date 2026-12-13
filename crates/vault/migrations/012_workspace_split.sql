CREATE TABLE workspace_split (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    upper_host INTEGER REFERENCES hosts(id) ON DELETE CASCADE,
    lower_host INTEGER REFERENCES hosts(id) ON DELETE CASCADE,
    upper_ratio REAL NOT NULL CHECK (upper_ratio > 0 AND upper_ratio < 1),
    lower_focused INTEGER NOT NULL CHECK (lower_focused IN (0, 1))
);
