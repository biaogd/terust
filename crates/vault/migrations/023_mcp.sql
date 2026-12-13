-- All tables in this migration are local only. An enabled server still has no
-- clients, and a new client has no hosts, until explicitly granted access.
CREATE TABLE IF NOT EXISTS mcp_state (
    singleton INTEGER PRIMARY KEY CHECK(singleton=1),
    enabled INTEGER NOT NULL DEFAULT 0,
    control BLOB,
    log_epoch INTEGER NOT NULL DEFAULT 0
);
INSERT OR IGNORE INTO mcp_state(singleton) VALUES(1);
CREATE TABLE IF NOT EXISTS mcp_clients (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    label TEXT NOT NULL UNIQUE,
    verifier BLOB UNIQUE NOT NULL,
    sealed BLOB NOT NULL
);
CREATE TABLE IF NOT EXISTS mcp_grants (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    client INTEGER NOT NULL REFERENCES mcp_clients(id) ON DELETE CASCADE,
    host INTEGER NOT NULL REFERENCES hosts(id) ON DELETE CASCADE,
    address TEXT NOT NULL COLLATE NOCASE,
    port INTEGER NOT NULL,
    fingerprint TEXT NOT NULL,
    policy TEXT NOT NULL,
    UNIQUE(client,host)
);
CREATE TABLE IF NOT EXISTS mcp_audit (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    created INTEGER NOT NULL DEFAULT (unixepoch()),
    client INTEGER NOT NULL,
    host INTEGER NOT NULL,
    operation TEXT NOT NULL,
    outcome TEXT NOT NULL,
    duration INTEGER NOT NULL,
    log INTEGER REFERENCES session_logs(id) ON DELETE SET NULL,
    grant_id INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS mcp_log_link ON mcp_audit(log);
CREATE TRIGGER IF NOT EXISTS mcp_logging_changed AFTER UPDATE ON desktop_preferences
WHEN CASE WHEN json_valid(OLD.preferences) AND json_valid(NEW.preferences)
 THEN json_extract(NEW.preferences,'$.session_logs') IS NOT json_extract(OLD.preferences,'$.session_logs') ELSE 1 END
BEGIN
    UPDATE mcp_state SET log_epoch=log_epoch+1;
END;
