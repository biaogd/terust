-- Local only. Reserve task IDs in blocks, never from the audit or sync sequence.
-- Leave the low IDs used by older per-process counters behind.
CREATE TABLE IF NOT EXISTS mcp_runtime (
    singleton INTEGER PRIMARY KEY CHECK(singleton=1),
    next_task INTEGER NOT NULL DEFAULT 1099511627776,
    generation INTEGER NOT NULL DEFAULT 0
);
INSERT OR IGNORE INTO mcp_runtime(singleton) VALUES(1);

-- A quick off/on cycle between two maintenance ticks must still end old sessions.
CREATE TRIGGER IF NOT EXISTS mcp_disabled AFTER UPDATE OF enabled ON mcp_state
WHEN OLD.enabled=1 AND NEW.enabled=0
BEGIN
    UPDATE mcp_runtime SET generation=generation+1;
END;
