-- Never silently fall back to a direct connection when a jump host disappears.
-- Defer validation so an entire chain can be removed in a single transaction.
CREATE TABLE IF NOT EXISTS host_chain (
    host_id INTEGER NOT NULL REFERENCES hosts(id) ON DELETE CASCADE,
    position INTEGER NOT NULL CHECK(position >= 0),
    jump_id INTEGER NOT NULL REFERENCES hosts(id) DEFERRABLE INITIALLY DEFERRED,
    PRIMARY KEY(host_id, position),
    UNIQUE(host_id, jump_id),
    CHECK(host_id <> jump_id)
);
CREATE INDEX IF NOT EXISTS chain_jump ON host_chain(jump_id);
CREATE TRIGGER IF NOT EXISTS revoke_changed_route AFTER INSERT ON host_chain BEGIN
    DELETE FROM mcp_grants WHERE host=NEW.host_id;
END;
