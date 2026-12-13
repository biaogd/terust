-- The outer UPSERT conflict policy also applies to trigger statements.
DROP TRIGGER IF EXISTS register_changed_group;
CREATE TRIGGER register_changed_group AFTER UPDATE OF group_name ON hosts
WHEN NEW.group_name <> '' AND NOT EXISTS (SELECT 1 FROM host_groups WHERE name=NEW.group_name)
BEGIN
    INSERT INTO host_groups(name) VALUES (NEW.group_name);
END;
CREATE TABLE IF NOT EXISTS sync_state (
    id INTEGER PRIMARY KEY CHECK(id=1),
    sealed BLOB NOT NULL
);
CREATE TABLE IF NOT EXISTS sync_ids (
    kind TEXT NOT NULL,
    local INTEGER NOT NULL,
    uid TEXT NOT NULL UNIQUE,
    PRIMARY KEY(kind,local)
);
CREATE TABLE IF NOT EXISTS sync_fingerprints (
    address TEXT COLLATE NOCASE NOT NULL,
    port INTEGER NOT NULL,
    fingerprint TEXT NOT NULL,
    PRIMARY KEY(address,port)
);
CREATE TRIGGER IF NOT EXISTS sync_pin_accepted AFTER INSERT ON known_hosts BEGIN
    DELETE FROM sync_fingerprints WHERE address=NEW.address AND port=NEW.port;
END;
CREATE TRIGGER IF NOT EXISTS sync_host_deleted AFTER DELETE ON hosts BEGIN
    DELETE FROM sync_ids WHERE kind='host' AND local=OLD.id;
END;
CREATE TRIGGER IF NOT EXISTS sync_key_deleted AFTER DELETE ON private_keys BEGIN
    DELETE FROM sync_ids WHERE kind='key' AND local=OLD.id;
END;
CREATE TRIGGER IF NOT EXISTS sync_rule_deleted AFTER DELETE ON local_forwarding BEGIN
    DELETE FROM sync_ids WHERE kind='rule' AND local=OLD.id;
END;
CREATE TRIGGER IF NOT EXISTS sync_snippet_deleted AFTER DELETE ON snippets BEGIN
    DELETE FROM sync_ids WHERE kind='snippet' AND local=OLD.id;
END;
