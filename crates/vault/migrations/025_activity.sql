-- Never infer the identity of an old audit event from a current host row.
ALTER TABLE mcp_audit ADD COLUMN source_label BLOB;
ALTER TABLE mcp_grants ADD COLUMN credential_epoch INTEGER NOT NULL DEFAULT 0;
CREATE TABLE change_counters(
    id INTEGER PRIMARY KEY CHECK(id=1),
    portable INTEGER NOT NULL DEFAULT 0,
    access INTEGER NOT NULL DEFAULT 0
);
INSERT INTO change_counters(id) VALUES(1);
CREATE INDEX IF NOT EXISTS mcp_grants_host ON mcp_grants(host);
