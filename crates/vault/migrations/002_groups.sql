CREATE TABLE host_groups (name TEXT PRIMARY KEY NOT NULL);
INSERT INTO host_groups SELECT DISTINCT group_name FROM hosts WHERE group_name <> '';

CREATE TRIGGER register_host_group AFTER INSERT ON hosts WHEN NEW.group_name <> ''
BEGIN
    INSERT OR IGNORE INTO host_groups VALUES (NEW.group_name);
END;
CREATE TRIGGER register_changed_group AFTER UPDATE OF group_name ON hosts WHEN NEW.group_name <> ''
BEGIN
    INSERT OR IGNORE INTO host_groups VALUES (NEW.group_name);
END;
