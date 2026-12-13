CREATE TABLE IF NOT EXISTS hosts (
    id INTEGER PRIMARY KEY,
    label TEXT NOT NULL,
    address TEXT NOT NULL,
    port INTEGER NOT NULL,
    username TEXT NOT NULL,
    group_name TEXT NOT NULL,
    key_path TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS known_hosts (
    address TEXT COLLATE NOCASE NOT NULL,
    port INTEGER NOT NULL,
    fingerprint TEXT NOT NULL,
    PRIMARY KEY (address, port)
);
