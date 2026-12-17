-- Local presentation metadata only. Older audits remain independent operations.
CREATE TABLE IF NOT EXISTS mcp_audit_tasks (
    audit INTEGER PRIMARY KEY REFERENCES mcp_audit(id) ON DELETE CASCADE,
    sealed BLOB NOT NULL
);
-- A command preview has exactly the same lifetime as its transcript.
CREATE TABLE IF NOT EXISTS mcp_command_previews (
    log INTEGER PRIMARY KEY REFERENCES session_logs(id) ON DELETE CASCADE,
    sealed BLOB NOT NULL
);
