CREATE TRIGGER IF NOT EXISTS mcp_host_changed AFTER UPDATE ON hosts
WHEN NEW.username<>OLD.username OR NEW.address<>OLD.address OR NEW.port<>OLD.port
  OR NEW.key_id IS NOT OLD.key_id OR NEW.key_path<>OLD.key_path
  OR NEW.inherit_ssh_port<>OLD.inherit_ssh_port OR NEW.group_name<>OLD.group_name
BEGIN
    DELETE FROM mcp_grants WHERE host=OLD.id;
END;
CREATE TRIGGER IF NOT EXISTS mcp_pin_removed AFTER DELETE ON known_hosts BEGIN
    DELETE FROM mcp_grants WHERE address=OLD.address AND port=OLD.port;
END;
CREATE TRIGGER IF NOT EXISTS mcp_pin_changed AFTER UPDATE ON known_hosts
WHEN NEW.fingerprint<>OLD.fingerprint OR NEW.address<>OLD.address OR NEW.port<>OLD.port
BEGIN
    DELETE FROM mcp_grants WHERE address=OLD.address AND port=OLD.port;
END;
