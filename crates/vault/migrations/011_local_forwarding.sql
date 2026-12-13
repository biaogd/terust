CREATE TABLE local_forwarding (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    label TEXT NOT NULL,
    host_id INTEGER REFERENCES hosts(id) ON DELETE SET NULL,
    bind_address TEXT NOT NULL,
    bind_port INTEGER NOT NULL CHECK (bind_port BETWEEN 1 AND 65535),
    destination TEXT NOT NULL,
    destination_port INTEGER NOT NULL CHECK (destination_port BETWEEN 1 AND 65535)
);
