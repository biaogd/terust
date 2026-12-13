-- Preserve existing IDs and foreign keys. All new hosts (including copies and
-- remote inserts) allocate the next ID inside the same write transaction.
ALTER TABLE hosts ADD COLUMN revision INTEGER NOT NULL DEFAULT 0;
CREATE TABLE host_sequence (
    singleton INTEGER PRIMARY KEY CHECK(singleton=1),
    last_id INTEGER NOT NULL CHECK(typeof(last_id)='integer')
);
INSERT INTO host_sequence SELECT 1,max(
    coalesce((SELECT max(id) FROM hosts),0),
    coalesce((SELECT max(host) FROM mcp_audit),0)
);
CREATE TRIGGER host_insert_id AFTER INSERT ON hosts BEGIN
    UPDATE host_sequence SET last_id=max(last_id,NEW.id);
END;
CREATE TRIGGER host_revision AFTER UPDATE ON hosts
WHEN NEW.revision=OLD.revision BEGIN
    UPDATE hosts SET revision=revision+1 WHERE id=NEW.id;
END;
