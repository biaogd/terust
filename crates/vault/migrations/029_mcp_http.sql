-- Local only. Disabling MCP also withdraws consent to open a TCP listener.
UPDATE mcp_runtime SET http=0;
CREATE TRIGGER IF NOT EXISTS mcp_http_disabled AFTER UPDATE OF enabled ON mcp_state
WHEN NEW.enabled=0
BEGIN
    UPDATE mcp_runtime SET http=0;
END;
