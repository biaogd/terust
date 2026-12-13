ALTER TABLE local_forwarding RENAME TO forwarding_v17;
CREATE TABLE local_forwarding (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    label TEXT NOT NULL,
    host_id INTEGER REFERENCES hosts(id) ON DELETE SET NULL,
    bind_address TEXT NOT NULL,
    bind_port INTEGER NOT NULL CHECK (bind_port BETWEEN 1 AND 65535),
    kind TEXT NOT NULL CHECK (kind IN ('local', 'remote', 'dynamic')),
    destination TEXT,
    destination_port INTEGER CHECK (destination_port BETWEEN 1 AND 65535),
    CHECK ((kind = 'dynamic' AND destination IS NULL AND destination_port IS NULL)
        OR (kind <> 'dynamic' AND destination IS NOT NULL AND destination_port IS NOT NULL))
);
INSERT INTO local_forwarding
SELECT id, label, host_id, bind_address, bind_port, 'local', destination, destination_port
FROM forwarding_v17;
UPDATE sqlite_sequence SET seq = max(seq, coalesce(
    (SELECT seq FROM sqlite_sequence WHERE name = 'forwarding_v17'), 0))
WHERE name = 'local_forwarding';
DROP TABLE forwarding_v17;
