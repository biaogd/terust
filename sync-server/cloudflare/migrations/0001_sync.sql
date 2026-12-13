-- No open registration. A deployment administrator provisions one expiring digest.
CREATE TABLE setup (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    digest TEXT NOT NULL,
    expires INTEGER NOT NULL
);
CREATE TABLE vault (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    rev INTEGER NOT NULL,
    head TEXT NOT NULL,
    header TEXT NOT NULL,
    proof TEXT NOT NULL,
    vault_data TEXT NOT NULL
);
CREATE TRIGGER consume_setup AFTER INSERT ON vault
BEGIN
    DELETE FROM setup;
END;
-- The last encrypted delta is disposable. An older client requests a full checkpoint.
CREATE TABLE delta (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    head TEXT NOT NULL,
    data TEXT NOT NULL
);
