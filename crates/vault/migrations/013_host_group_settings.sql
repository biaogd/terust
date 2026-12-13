ALTER TABLE host_groups ADD COLUMN ssh_port INTEGER CHECK (ssh_port BETWEEN 1 AND 65535);
ALTER TABLE hosts ADD COLUMN inherit_ssh_port INTEGER NOT NULL DEFAULT 0 CHECK (inherit_ssh_port IN (0, 1));

DROP TRIGGER IF EXISTS register_host_group;
DROP TRIGGER IF EXISTS register_changed_group;

CREATE TRIGGER register_host_group AFTER INSERT ON hosts WHEN NEW.group_name <> ''
BEGIN
    INSERT OR IGNORE INTO host_groups(name) VALUES (NEW.group_name);
END;

CREATE TABLE tags (name TEXT PRIMARY KEY COLLATE NOCASE);
CREATE TABLE host_tags (
    host_id INTEGER NOT NULL REFERENCES hosts(id) ON DELETE CASCADE,
    tag TEXT NOT NULL COLLATE NOCASE REFERENCES tags(name),
    PRIMARY KEY(host_id,tag)
);
CREATE TRIGGER register_changed_group AFTER UPDATE OF group_name ON hosts WHEN NEW.group_name <> ''
BEGIN
    INSERT OR IGNORE INTO host_groups(name) VALUES (NEW.group_name);
END;
