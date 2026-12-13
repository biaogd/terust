CREATE TABLE private_keys (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    label TEXT NOT NULL CHECK (length(trim(label)) > 0),
    sealed BLOB NOT NULL
);

ALTER TABLE hosts ADD COLUMN key_id INTEGER REFERENCES private_keys(id)
    CHECK (key_id IS NULL OR key_path = '');
