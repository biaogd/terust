CREATE TABLE IF NOT EXISTS snippet_packages (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    label TEXT NOT NULL CHECK(length(trim(label)) > 0)
);
CREATE TABLE IF NOT EXISTS snippet_membership (
    snippet INTEGER PRIMARY KEY REFERENCES snippets(id) ON DELETE CASCADE,
    package INTEGER NOT NULL REFERENCES snippet_packages(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS snippets_by_package ON snippet_membership(package);
CREATE TABLE IF NOT EXISTS snippet_targets (
    snippet INTEGER NOT NULL REFERENCES snippets(id) ON DELETE CASCADE,
    host INTEGER NOT NULL REFERENCES hosts(id) ON DELETE CASCADE,
    PRIMARY KEY(snippet, host)
);
CREATE TRIGGER IF NOT EXISTS sync_package_deleted AFTER DELETE ON snippet_packages BEGIN
    DELETE FROM sync_ids WHERE kind='package' AND local=OLD.id;
END;
