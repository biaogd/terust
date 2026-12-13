WITH RECURSIVE
    group_count(total) AS (SELECT count(*) FROM host_groups),
    ancestry(host_id, parent, forwarding, theme, depth) AS (
        SELECT h.id, g.parent, g.agent_forwarding, g.ssh_theme, 1
        FROM hosts h JOIN host_groups g ON g.name = h.group_name
        WHERE h.inherit_forwarding = 1 OR h.ssh_theme IS NULL
        UNION ALL
        SELECT a.host_id, g.parent, g.agent_forwarding, g.ssh_theme, a.depth + 1
        FROM ancestry a JOIN host_groups g ON g.name = a.parent
        WHERE a.depth < (SELECT total FROM group_count)
    )
UPDATE hosts
SET agent_forwarding = CASE WHEN inherit_forwarding = 1 THEN COALESCE(
        (SELECT a.forwarding FROM ancestry a
         WHERE a.host_id = hosts.id AND a.forwarding IS NOT NULL ORDER BY a.depth LIMIT 1),
        0
    ) ELSE agent_forwarding END,
    ssh_theme = COALESCE(ssh_theme,
        (SELECT a.theme FROM ancestry a
         WHERE a.host_id = hosts.id AND a.theme IS NOT NULL ORDER BY a.depth LIMIT 1));
