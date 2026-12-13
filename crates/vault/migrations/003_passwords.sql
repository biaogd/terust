CREATE TABLE vault_key (singleton INTEGER PRIMARY KEY CHECK(singleton = 1), account TEXT NOT NULL);
CREATE TABLE host_passwords (host_id INTEGER PRIMARY KEY REFERENCES hosts(id) ON DELETE CASCADE, sealed BLOB NOT NULL);
