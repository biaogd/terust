-- Local evidence of the route reviewed for this grant. No row grants access
-- to a gateway. A v31 direct grant has an empty route.
CREATE TABLE IF NOT EXISTS mcp_grant_hops (
    grant_id INTEGER NOT NULL REFERENCES mcp_grants(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    jump_id INTEGER NOT NULL,
    address TEXT NOT NULL COLLATE NOCASE,
    port INTEGER NOT NULL,
    username TEXT NOT NULL,
    fingerprint TEXT NOT NULL,
    PRIMARY KEY(grant_id, position)
);
CREATE INDEX IF NOT EXISTS mcp_jump ON mcp_grant_hops(jump_id);

-- v31 already revokes direct grants on INSERT.
CREATE TRIGGER IF NOT EXISTS revoke_removed_route AFTER DELETE ON host_chain BEGIN
    DELETE FROM mcp_grants WHERE host=OLD.host_id;
END;
CREATE TRIGGER IF NOT EXISTS revoke_updated_route AFTER UPDATE ON host_chain BEGIN
    DELETE FROM mcp_grants WHERE host IN (OLD.host_id,NEW.host_id);
END;
