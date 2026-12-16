-- Old events do not prove an exact exit code or whether a request was sent.
ALTER TABLE mcp_audit ADD COLUMN exit_code INTEGER;
ALTER TABLE mcp_audit ADD COLUMN error TEXT;
