use anyhow::Result;
use rusqlite::Connection;
use tempfile::tempdir;
use terust_model::{
    Authentication, BackspaceMode, Endpoint, HostId, KnownHosts, LocalForwardProfile,
};
use terust_vault::Vault;

fn seed_v18(db: &Connection) -> Result<()> {
    db.execute_batch(concat!(
        include_str!("../migrations/001_initial.sql"),
        include_str!("../migrations/002_groups.sql"),
        include_str!("../migrations/003_passwords.sql"),
        include_str!("../migrations/004_agent_forwarding.sql"),
        include_str!("../migrations/005_telnet.sql"),
        include_str!("../migrations/006_telnet_encoding.sql"),
        include_str!("../migrations/007_telnet_theme.sql"),
        include_str!("../migrations/008_ssh_theme.sql"),
        include_str!("../migrations/009_backspace.sql"),
        include_str!("../migrations/010_keychain.sql"),
        include_str!("../migrations/011_local_forwarding.sql"),
        include_str!("../migrations/012_workspace_split.sql"),
        "ALTER TABLE host_groups ADD COLUMN parent TEXT REFERENCES host_groups(name) ON DELETE SET NULL;",
        include_str!("../migrations/013_host_group_settings.sql"),
        include_str!("../migrations/014_snippets.sql"),
        include_str!("../migrations/015_key_algorithm.sql"),
        include_str!("../migrations/016_key_details.sql"),
        include_str!("../migrations/017_terminal_settings.sql"),
        include_str!("../migrations/018_forwarding.sql"),
        "INSERT INTO private_keys(id,label,sealed) VALUES(11,'fixture',X'1234');
         INSERT INTO hosts(id,label,address,port,username,group_name,key_path,key_id)
           VALUES(9,'Before','example.test',22,'qa','Group','',11);
         INSERT INTO host_passwords VALUES(9,X'4567');
         INSERT INTO local_forwarding VALUES(3,'old',9,'127.0.0.1',9090,'dynamic',NULL,NULL);
         PRAGMA user_version=18;"
    ))?;
    Ok(())
}

#[test]
fn partial_v28_upgrade_resets_http_restores_trigger_and_keeps_task_counter() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("partial.sqlite3");
    let vault = Vault::open(&path)?;
    let end = vault.reserve_mcp_task_ids()?.end;
    drop(vault);
    Connection::open(&path)?.execute_batch(
        "DROP TRIGGER mcp_http_disabled;
         UPDATE mcp_state SET enabled=1;
         UPDATE mcp_runtime SET http=1;
         PRAGMA user_version=28;",
    )?;
    let upgraded = Vault::open(&path)?;
    assert!(upgraded.mcp_enabled()?);
    assert!(!upgraded.mcp_http_enabled()?);
    assert_eq!(upgraded.reserve_mcp_task_ids()?.start, end);
    upgraded.enable_mcp_http(true)?;
    upgraded.enable_mcp(false)?;
    Connection::open(path)?.execute("UPDATE mcp_state SET enabled=1", [])?;
    assert!(!upgraded.mcp_http_enabled()?);
    Ok(())
}

#[test]
fn v27_upgrade_keeps_client_binding_audit_and_reserves_disjoint_task_ranges() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("v27.sqlite3");
    let db = Connection::open(&path)?;
    seed_v18(&db)?;
    db.execute_batch(concat!(
        include_str!("../migrations/019_sync.sql"),
        include_str!("../migrations/020_desktop.sql"),
        include_str!("../migrations/021_snippet_packages.sql"),
        include_str!("../migrations/022_session_logs.sql"),
        include_str!("../migrations/023_mcp.sql"),
        include_str!("../migrations/023_mcp_bindings.sql"),
        include_str!("../migrations/024_host_versions.sql"),
        include_str!("../migrations/025_activity.sql"),
        include_str!("../migrations/026_recent_connections.sql"),
        include_str!("../migrations/027_mcp_results.sql"),
        "UPDATE mcp_state SET enabled=1;
         INSERT INTO known_hosts VALUES('example.test',22,'pinned');
         INSERT INTO mcp_audit(client,host,operation,outcome,duration,grant_id,exit_code)
         VALUES(2,9,'exec','success',10,1,0);
         PRAGMA user_version=27;"
    ))?;
    let verifier = ring::digest::digest(&ring::digest::SHA256, b"fixture-token");
    db.execute(
        "INSERT INTO mcp_clients(id,label,verifier,sealed) VALUES(2,'Demo',?,X'9876')",
        [verifier.as_ref()],
    )?;
    db.execute(
        "INSERT INTO mcp_grants(id,client,host,address,port,fingerprint,policy)
         VALUES(1,2,9,'example.test',22,'pinned',?)",
        [r#"{"access":"ask","snippets":{},"files":"disabled","root":"","logs":false,"group":null}"#],
    )?;
    let first = Vault::open(&path)?;
    let (client, generation) = first.authenticate_mcp_session("fixture-token")?;
    assert!(!first.mcp_http_enabled()?);
    first.enable_mcp_http(true)?;
    assert_eq!(client.label, "Demo");
    let grants = first.mcp_session_grants(&client, generation)?;
    assert_eq!(grants.len(), 1);
    assert_eq!(grants[0].host.id, HostId(9));
    assert_eq!(grants[0].policy.access, terust_vault::mcp::Access::Ask);
    assert_eq!(first.recent_activity()?[0].exit_code, Some(0));
    assert_eq!(
        db.query_row("SELECT hex(sealed) FROM mcp_clients", [], |r| r
            .get::<_, String>(0))?,
        "9876"
    );
    let second = Vault::open(&path)?;
    let before = (first.local_revision(), first.access_revision()?);
    let a = first.reserve_mcp_task_ids()?;
    let b = second.reserve_mcp_task_ids()?;
    assert!(a.start > u64::from(u32::MAX) && b.start >= a.end);
    assert_eq!(before, (first.local_revision(), first.access_revision()?));
    drop((first, second));
    let reopened = Vault::open(&path)?;
    assert!(reopened.reserve_mcp_task_ids()?.start >= b.end);
    assert!(reopened.mcp_http_enabled()?);
    reopened.enable_mcp(false)?;
    assert!(!reopened.mcp_http_enabled()?);
    assert!(reopened.enable_mcp_http(true).is_err());
    db.execute("UPDATE mcp_runtime SET next_task=?1", [(1i64 << 53) - 1024])?;
    assert_eq!(reopened.reserve_mcp_task_ids()?.last(), Some((1 << 53) - 1));
    assert!(reopened.reserve_mcp_task_ids().is_err());
    Ok(())
}

#[test]
fn v26_audit_keeps_old_outcomes_without_guessing_exit_codes() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("v26.sqlite3");
    let db = Connection::open(&path)?;
    seed_v18(&db)?;
    db.execute_batch(concat!(
        include_str!("../migrations/019_sync.sql"),
        include_str!("../migrations/020_desktop.sql"),
        include_str!("../migrations/021_snippet_packages.sql"),
        include_str!("../migrations/022_session_logs.sql"),
        include_str!("../migrations/023_mcp.sql"),
        include_str!("../migrations/023_mcp_bindings.sql"),
        include_str!("../migrations/024_host_versions.sql"),
        include_str!("../migrations/025_activity.sql"),
        include_str!("../migrations/026_recent_connections.sql"),
        "INSERT INTO mcp_audit(client,host,operation,outcome,duration,grant_id)
         VALUES(1,9,'exec','completed',1,1),(1,9,'exec','timed_out',2,1);
         PRAGMA user_version=26;"
    ))?;
    let vault = Vault::open(&path)?;
    let audit = vault.recent_activity()?;
    assert_eq!(audit.len(), 2);
    assert_eq!(audit[0].outcome, "timed_out");
    assert_eq!(audit[1].outcome, "completed");
    assert!(
        audit
            .iter()
            .all(|a| a.exit_code.is_none() && a.error.is_none())
    );
    assert_eq!(Vault::open(&path)?.recent_activity()?.len(), 2);
    Ok(())
}

#[test]
fn v25_recent_connections_are_local_bounded_and_follow_host_ids() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("v25.sqlite3");
    let db = Connection::open(&path)?;
    seed_v18(&db)?;
    db.execute_batch(concat!(
        include_str!("../migrations/019_sync.sql"),
        include_str!("../migrations/020_desktop.sql"),
        include_str!("../migrations/021_snippet_packages.sql"),
        include_str!("../migrations/022_session_logs.sql"),
        include_str!("../migrations/023_mcp.sql"),
        include_str!("../migrations/023_mcp_bindings.sql"),
        include_str!("../migrations/024_host_versions.sql"),
        include_str!("../migrations/025_activity.sql"),
        "PRAGMA user_version=25;"
    ))?;
    let vault = Vault::open(&path)?;
    assert!(vault.recent_connections()?.is_empty());
    let original = HostId(9);
    let copy = vault.duplicate_host(original)?;
    let rev = vault.local_revision();
    vault.record_connection(original)?;
    vault.mark_ubuntu(original)?;
    vault.record_connection(copy)?;
    vault.record_connection(original)?;
    assert_eq!(vault.local_revision(), rev);
    assert_eq!(
        Vault::open(&path)?.recent_connections()?,
        [(original, true), (copy, false)]
    );
    assert_eq!(
        db.query_row(
            "SELECT hex(sealed) FROM host_passwords WHERE host_id=9",
            [],
            |row| row.get::<_, String>(0)
        )?,
        "4567"
    );
    vault.remove_host(copy)?;
    vault.record_connection(copy)?;
    assert_eq!(vault.recent_connections()?, [(original, true)]);
    for _ in 0..50 {
        vault.record_connection(vault.duplicate_host(original)?)?;
    }
    let recent = vault.recent_connections()?;
    assert_eq!(recent.len(), 50);
    assert!(!recent.iter().any(|(id, _)| *id == original));
    Ok(())
}

#[test]
fn v24_upgrade_keeps_legacy_audit_unattributed_and_tracks_external_changes() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("v24.sqlite3");
    let db = Connection::open(&path)?;
    seed_v18(&db)?;
    db.execute_batch(concat!(
        include_str!("../migrations/019_sync.sql"),
        include_str!("../migrations/020_desktop.sql"),
        include_str!("../migrations/021_snippet_packages.sql"),
        include_str!("../migrations/022_session_logs.sql"),
        include_str!("../migrations/023_mcp.sql"),
        include_str!("../migrations/023_mcp_bindings.sql"),
        include_str!("../migrations/024_host_versions.sql"),
        "INSERT INTO mcp_audit(client,host,operation,outcome,duration,grant_id) VALUES(1,9,'exec','completed',0,1);
         PRAGMA user_version=24;"
    ))?;
    let view = Vault::open(&path)?;
    let editor = Vault::open(&path)?;
    let old = view.recent_activity()?.remove(0);
    assert_eq!(old.host, 9);
    assert!(old.host_label.is_none());
    let (portable, access) = (view.local_revision(), view.access_revision()?);
    editor.save_desktop_preferences("{}")?;
    assert_eq!(view.local_revision(), portable);
    assert_eq!(view.access_revision()?, access);
    let mut h = editor.hosts()?.remove(0);
    h.profile.label = "different".into();
    editor.save(Some(h.id), &h.profile)?;
    assert_ne!(view.local_revision(), portable);
    assert_ne!(view.access_revision()?, access);
    assert!(view.recent_activity()?[0].host_label.is_none());
    assert_eq!(
        db.query_row(
            "SELECT hex(sealed) FROM host_passwords WHERE host_id=9",
            [],
            |r| r.get::<_, String>(0)
        )?,
        "4567"
    );
    Ok(())
}

#[test]
fn v23_host_versions_survive_reopen_and_reject_stale_writes_and_deletes() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("v23.sqlite3");
    let db = Connection::open(&path)?;
    seed_v18(&db)?;
    db.execute_batch(concat!(
        include_str!("../migrations/019_sync.sql"),
        include_str!("../migrations/020_desktop.sql"),
        include_str!("../migrations/021_snippet_packages.sql"),
        include_str!("../migrations/022_session_logs.sql"),
        include_str!("../migrations/023_mcp.sql"),
        include_str!("../migrations/023_mcp_bindings.sql"),
        "INSERT INTO mcp_audit(client,host,operation,outcome,duration,grant_id) VALUES(1,17,'exec','completed',0,1);
         PRAGMA user_version=23;"
    ))?;
    let first = Vault::open(&path)?;
    let second = Vault::open(&path)?;
    let original = first.hosts()?.remove(0);
    assert_eq!(original.id, HostId(9));
    assert_eq!(first.forwards()?[0].profile.host, Some(original.id));
    let new_id = second.duplicate_host(original.id)?;
    assert!(new_id.0 > 17);
    let copy = second
        .hosts()?
        .into_iter()
        .find(|h| h.id == new_id)
        .unwrap();
    let mut edit = original.profile.clone();
    edit.label = "newer".into();
    let expected = Some((original.id, original.revision));
    let updated = second.save_reviewed_host(expected, &edit, false, None, None, None)?;
    assert!(updated.revision > original.revision);
    assert!(
        first
            .save_reviewed_host(expected, &original.profile, false, None, None, None)
            .is_err()
    );
    assert!(first.remove_reviewed_hosts(&[copy, original]).is_err());
    assert_eq!(first.hosts()?.len(), 2);
    assert_eq!(
        db.query_row(
            "SELECT hex(sealed) FROM host_passwords WHERE host_id=9",
            [],
            |r| r.get::<_, String>(0)
        )?,
        "4567"
    );
    second.remove_host(new_id)?;
    let another = Vault::open(&path)?.duplicate_host(updated.id)?;
    assert!(another.0 > new_id.0);
    assert!(first.save(Some(new_id), &edit).is_err());
    assert!(first.hosts()?.contains(&updated));
    Ok(())
}

#[test]
fn v18_upgrade_preserves_local_bindings_and_does_not_enable_sync() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("v18.db");
    let db = Connection::open(&path)?;
    seed_v18(&db)?;
    let vault = Vault::open(&path)?;
    assert!(vault.sync_state()?.is_none());
    assert_eq!(
        vault.hosts()?[0].profile.target.auth.key_id().unwrap().0,
        11
    );
    assert_eq!(vault.forwards()?[0].profile.host, Some(HostId(9)));
    assert_eq!(
        db.query_row("SELECT hex(sealed) FROM host_passwords", [], |r| r
            .get::<_, String>(0))?,
        "4567"
    );
    let first = vault.snapshot(false)?;
    assert!(first == Vault::open(&path)?.snapshot(false)?);
    Ok(())
}

#[test]
fn upgrades_unversioned_hosts_and_pins_without_reassigning_ids() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("vault.sqlite3");
    // Independent fixture frozen from the original desktop application.
    Connection::open(&path)?.execute_batch("
        CREATE TABLE hosts(id INTEGER PRIMARY KEY,label TEXT NOT NULL,address TEXT NOT NULL,port INTEGER NOT NULL,username TEXT NOT NULL,group_name TEXT NOT NULL,key_path TEXT NOT NULL);
        CREATE TABLE known_hosts(address TEXT COLLATE NOCASE NOT NULL,port INTEGER NOT NULL,fingerprint TEXT NOT NULL,PRIMARY KEY(address,port));
        INSERT INTO hosts VALUES(42,'Staging','staging.example',2222,'dev','Ops','');
        INSERT INTO known_hosts VALUES('Staging.Example',2222,'pin-A');")?;
    let vault = Vault::open(&path)?;
    let host = vault.hosts()?.pop().unwrap();
    assert_eq!(host.id, HostId(42));
    let mut profile = host.profile;
    assert!(!profile.agent_forwarding);
    profile.agent_forwarding = true;
    assert_eq!(profile.target.auth, Authentication::Password);
    assert_eq!(
        vault.fingerprint(&profile.target.endpoint)?.as_deref(),
        Some("pin-A")
    );
    profile.target.auth = Authentication::PrivateKey {
        path: "~/.ssh/staging".into(),
    };
    profile.group = "Production".into();
    assert_eq!(vault.save(Some(host.id), &profile)?, host.id);
    assert_eq!(Vault::open(&path)?.hosts()?[0].profile, profile);
    let version: i64 =
        Connection::open(&path)?.pragma_query_value(None, "user_version", |r| r.get(0))?;
    assert_eq!(version, 32);
    assert!(profile.telnet.is_none());
    let copy = vault.duplicate_host(host.id)?;
    assert!(
        vault
            .hosts()?
            .iter()
            .find(|h| h.id == copy)
            .unwrap()
            .profile
            .agent_forwarding
    );
    assert_eq!(vault.groups()?, ["Ops", "Production"]);
    let child = terust_model::HostGroup {
        name: "Ops".into(),
        parent: Some("Production".into()),
        ssh_port: None,
    };
    vault.save_host_group(&child, true)?;
    assert!(
        vault
            .save_host_group(
                &terust_model::HostGroup {
                    name: "Production".into(),
                    parent: Some("Ops".into()),
                    ssh_port: Some(4242),
                },
                true
            )
            .is_err()
    );
    assert!(
        vault
            .move_hosts_to_group(&[host.id, HostId(999)], Some("Ops"))
            .is_err()
    );
    assert_eq!(
        vault
            .hosts()?
            .iter()
            .find(|record| record.id == host.id)
            .unwrap()
            .profile
            .group,
        "Production"
    );
    assert_eq!(vault.ssh_port(host.id)?, 2222);
    vault.save_host_edit(
        Some(copy),
        &profile,
        true,
        None,
        None,
        Some(&["Test tag".into()]),
    )?;
    vault.move_hosts_to_group(&[copy], Some("Ops"))?;
    assert_eq!(vault.host_tags()?[&copy], ["Test tag"]);
    let fork = vault.duplicate_host(copy)?;
    assert!(vault.inherits_ssh_port(fork)?);
    assert_eq!(vault.host_tags()?[&fork], ["Test tag"]);
    vault.remove_hosts(&[copy, fork])?;
    assert_eq!(vault.tags()?, ["Test tag"]);
    let mut rule = LocalForwardProfile {
        label: "Local Rule".into(),
        host: Some(host.id),
        bind: "[::1]:15432".parse()?,
        destination: Endpoint {
            address: "localhost".into(),
            port: 5432,
        },
    };
    let id = vault.save_local_forward(None, &rule)?;
    let reopened = Vault::open(&path)?;
    assert_eq!(reopened.local_forwards()?[0].profile, rule);
    reopened.remove_host(host.id)?;
    rule.host = None;
    assert_eq!(reopened.local_forwards()?[0].id, id);
    assert_eq!(reopened.local_forwards()?[0].profile, rule);
    assert_eq!(
        reopened.fingerprint(&profile.target.endpoint)?.as_deref(),
        Some("pin-A")
    );
    Ok(())
}

#[test]
fn upgrades_v17_forwards_and_keeps_each_type_across_reopen() -> Result<()> {
    use terust_model::{ForwardProfile, ForwardTarget};
    let dir = tempdir()?;
    let path = dir.path().join("forwarding.sqlite3");
    drop(Vault::open(&path)?);
    let db = Connection::open(&path)?;
    db.execute_batch("DROP TABLE local_forwarding;")?;
    db.execute_batch(include_str!("../migrations/011_local_forwarding.sql"))?;
    db.execute_batch(
        "INSERT INTO hosts(id,label,address,port,username,group_name,key_path)
        VALUES(5,'Lab','127.0.0.1',22,'test','','');
        INSERT INTO local_forwarding VALUES(91,'Old',5,'::1',3001,'db.test',5432);
        INSERT INTO local_forwarding VALUES(92,'Detached',NULL,'127.0.0.1',3002,'localhost',9000);
        PRAGMA user_version=17;",
    )?;
    drop(db);
    let vault = Vault::open(&path)?;
    let old = vault.local_forwards()?;
    assert_eq!(old[0].profile.host, None);
    assert_eq!(old[1].id, 91);
    assert_eq!(old[1].profile.host, Some(HostId(5)));
    assert_eq!(old[1].profile.bind, "[::1]:3001".parse()?);
    assert_eq!(old[1].profile.destination.to_string(), "db.test:5432");
    let mut profile = ForwardProfile {
        host: Some(HostId(5)),
        label: "Remote".into(),
        bind: "127.0.0.1:3003".parse()?,
        target: ForwardTarget::Remote(old[1].profile.destination.clone()),
    };
    let reverse = vault.save_forward(None, &profile)?;
    profile.label = "SOCKS".into();
    profile.target = ForwardTarget::Dynamic;
    assert!(vault.save_forward(Some(reverse), &profile).is_err());
    let dynamic = vault.save_forward(None, &profile)?;
    let copy = vault.duplicate_forward(dynamic)?;
    let vault = Vault::open(&path)?;
    let rules = vault.forwards()?;
    assert_eq!(rules[0].profile.label, "SOCKS copy");
    assert_eq!(rules[1].profile, profile);
    assert!(matches!(rules[2].profile.target, ForwardTarget::Remote(_)));
    assert_eq!(vault.local_forwards()?, old);
    vault.remove_forward(copy)?;
    assert!(vault.remove_forward(copy).is_err());
    vault.remove_host(HostId(5))?;
    assert!(vault.forwards()?.iter().all(|r| r.profile.host.is_none()));
    Ok(())
}

#[test]
fn upgrades_v14_key_records_without_unlocking_or_reassigning_them() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("vault.sqlite3");
    drop(Vault::open(&path)?);
    Connection::open(&path)?.execute_batch(
        "ALTER TABLE private_keys DROP COLUMN algorithm;
         ALTER TABLE private_keys DROP COLUMN public_key;
         ALTER TABLE private_keys DROP COLUMN certificate;
         INSERT INTO private_keys(id,label,sealed) VALUES(42,'Legacy key',X'01234567');
         INSERT INTO hosts(id,label,address,port,username,group_name,key_path,key_id)
             VALUES(17,'Bound host','fixture.invalid',22,'tester','','',42);
         PRAGMA user_version=14;",
    )?;

    let vault = Vault::open(&path)?;
    let keys = vault.keys()?;
    assert_eq!(keys.len(), 1);
    assert_eq!(keys[0].id.0, 42);
    assert_eq!(keys[0].label, "Legacy key");
    assert_eq!(keys[0].algorithm, None);
    assert_eq!(
        vault.hosts()?[0].profile.target.auth.key_id(),
        Some(keys[0].id)
    );
    let sealed: Vec<u8> = Connection::open(&path)?.query_row(
        "SELECT sealed FROM private_keys WHERE id=42",
        [],
        |row| row.get(0),
    )?;
    assert_eq!(sealed, [0x01, 0x23, 0x45, 0x67]);
    Ok(())
}

#[test]
fn concurrent_first_use_cannot_replace_an_existing_pin() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("vault");
    let endpoint = Endpoint {
        address: "db.example".into(),
        port: 22,
    };
    let a = Vault::open(&path)?;
    let b = Vault::open(&path)?;
    let barrier = std::sync::Barrier::new(2);
    let accepted = std::thread::scope(|scope| {
        let left = scope.spawn(|| {
            barrier.wait();
            a.trust(&endpoint, "A").is_ok()
        });
        barrier.wait();
        let right = b.trust(&endpoint, "B").is_ok();
        (left.join().unwrap(), right)
    });
    assert_ne!(accepted.0, accepted.1);
    assert_eq!(
        a.fingerprint(&endpoint)?.unwrap(),
        if accepted.0 { "A" } else { "B" }
    );
    Ok(())
}

#[test]
fn bulk_removal_rolls_back_if_any_selected_host_is_missing() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("vault");
    let vault = Vault::open(&path)?;
    Connection::open(&path)?.execute(
        "INSERT INTO hosts(id,label,address,port,username,group_name,key_path) VALUES(1, 'Lab', '127.0.0.1', 22, '', '', '')",
        [],
    )?;
    let source = HostId(1);
    let copy = vault.duplicate_host(source)?;
    let missing = HostId(500);
    assert!(vault.remove_hosts(&[copy, missing]).is_err());
    assert_eq!(vault.hosts()?.len(), 2);
    vault.remove_hosts(&[copy, source])?;
    assert!(vault.hosts()?.is_empty());
    Ok(())
}

#[test]
fn duplicate_numbers_follow_the_copy_family_across_vault_connections() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("vault");
    let vault = Vault::open(&path)?;
    Connection::open(&path)?.execute(
        "INSERT INTO hosts(id,label,address,port,username,group_name,key_path) VALUES(1, 'Lab %_ copycat', 'lab.example.test', 2222, 'ops', 'Lab', '/key')", [],
    )?;
    let original = HostId(1);
    let first = vault.duplicate_host(original)?;
    let second = vault.duplicate_host(original)?;
    let third = vault.duplicate_host(first)?;
    vault.remove_host(second)?;
    let other = Vault::open(&path)?;
    std::thread::scope(|scope| -> Result<()> {
        let pending = scope.spawn(|| other.duplicate_host(third));
        vault.duplicate_host(original)?;
        pending.join().unwrap()?;
        Ok(())
    })?;
    let hosts = Vault::open(&path)?.hosts()?;
    assert_eq!(
        hosts
            .iter()
            .map(|h| h.profile.label.as_str())
            .collect::<Vec<_>>(),
        [
            "Lab %_ copycat",
            "Lab %_ copycat copy",
            "Lab %_ copycat copy 3",
            "Lab %_ copycat copy 4",
            "Lab %_ copycat copy 5",
        ]
    );
    assert!(
        hosts
            .iter()
            .all(|h| h.profile.target == hosts[0].profile.target && h.profile.group == "Lab")
    );
    Ok(())
}

#[test]
fn host_password_follows_copy_edit_and_removal_without_leaking_to_reused_ids() -> Result<()> {
    use terust_model::{HostProfile, SshTarget};
    let vault = Vault::open(std::path::Path::new(":memory:"))?;
    let profile = HostProfile {
        label: "Probe".into(),
        agent_forwarding: false,
        host_chain: Vec::new(),
        ssh_theme: None,
        backspace: Default::default(),
        telnet: None,
        group: String::new(),
        target: SshTarget {
            endpoint: Endpoint {
                address: "127.0.0.1".into(),
                port: 0,
            },
            username: String::new(),
            auth: Authentication::Password,
        },
    };
    let mut profile = profile;
    profile.telnet = Some(terust_model::TelnetConfig {
        theme: Some("Nord Dark".into()),
        encoding: "Big5".into(),
        port: 2323,
        username: "telnet-probe".into(),
    });
    let source =
        vault.save_with_passwords(None, &profile, Some("test value"), Some("telnet secret"))?;
    let copy = vault.duplicate_host(source)?;
    assert_eq!(
        vault
            .hosts()?
            .iter()
            .find(|h| h.id == copy)
            .unwrap()
            .profile
            .telnet,
        profile.telnet
    );
    vault.save_with_password(Some(source), &profile, Some("changed"))?;
    vault.save(Some(copy), &profile)?;
    assert_eq!(
        vault.telnet_password(copy)?.unwrap().as_str(),
        "telnet secret"
    );
    vault.save_with_passwords(Some(source), &profile, None, Some(""))?;
    assert!(vault.telnet_password(source)?.is_none());
    assert_eq!(
        vault.telnet_password(copy)?.unwrap().as_str(),
        "telnet secret"
    );
    assert_eq!(vault.password(copy)?.unwrap().as_str(), "test value");
    assert_eq!(vault.password(source)?.unwrap().as_str(), "changed");
    vault.save_with_password(Some(copy), &profile, Some(""))?;
    assert!(vault.password(copy)?.is_none());
    vault.remove_host(copy)?;
    vault.remove_host(source)?;
    let reused = vault.save(None, &profile)?;
    assert!(reused.0 > copy.0);
    assert!(vault.save(Some(source), &profile).is_err());
    assert!(vault.password(reused)?.is_none());
    assert!(vault.telnet_password(reused)?.is_none());
    assert!(profile.target.validate().is_err());
    Ok(())
}

#[test]
fn upgrades_v4_without_changing_ssh_credentials_or_enabling_telnet() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("vault");
    let db = Connection::open(&path)?;
    for migration in [
        include_str!("../migrations/001_initial.sql"),
        include_str!("../migrations/002_groups.sql"),
        include_str!("../migrations/003_passwords.sql"),
        include_str!("../migrations/004_agent_forwarding.sql"),
    ] {
        db.execute_batch(migration)?;
    }
    db.execute_batch(
        "PRAGMA user_version=4;
         INSERT INTO hosts VALUES(42,'v4','localhost',2222,'ops','Lab','/test/key',1);
         INSERT INTO host_passwords VALUES(42,x'12abcd');
         INSERT INTO vault_key VALUES(1,'test-key-reference');
         INSERT INTO known_hosts VALUES('localhost',2222,'test-pin');",
    )?;
    let vault = Vault::open(&path)?;
    let host = vault.hosts()?.remove(0);
    assert_eq!(host.id, HostId(42));
    assert!(host.profile.telnet.is_none() && host.profile.agent_forwarding);
    assert!(vault.telnet_password(host.id)?.is_none());
    assert_eq!(host.profile.target.auth.key_path(), Some("/test/key"));
    assert_eq!(
        vault.fingerprint(&host.profile.target.endpoint)?.as_deref(),
        Some("test-pin")
    );
    let (sealed, account): (Vec<u8>, String) = db.query_row(
        "SELECT sealed,account FROM host_passwords CROSS JOIN vault_key WHERE host_id=42",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    assert_eq!(sealed, [0x12, 0xab, 0xcd]);
    assert_eq!(account, "test-key-reference");
    Ok(())
}

#[test]
fn upgrades_v5_telnet_with_default_encoding_and_preserves_sealed_password() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("vault");
    let db = Connection::open(&path)?;
    for migration in [
        include_str!("../migrations/001_initial.sql"),
        include_str!("../migrations/002_groups.sql"),
        include_str!("../migrations/003_passwords.sql"),
        include_str!("../migrations/004_agent_forwarding.sql"),
        include_str!("../migrations/005_telnet.sql"),
    ] {
        db.execute_batch(migration)?;
    }
    db.execute_batch(
        "PRAGMA user_version=5;
         INSERT INTO hosts VALUES(42,'v5','localhost',22,'ssh-user','','',0);
         INSERT INTO host_telnet VALUES(42,2323,'telnet-user',x'12abcd');",
    )?;
    let vault = Vault::open(&path)?;
    let mut host = vault.hosts()?.remove(0);
    let telnet = host.profile.telnet.as_mut().unwrap();
    assert_eq!(telnet.port, 2323);
    assert_eq!(telnet.username, "telnet-user");
    assert_eq!(telnet.encoding, "UTF-8");
    telnet.encoding = "Big5".into();
    vault.save(Some(host.id), &host.profile)?;
    host.revision = vault.hosts()?[0].revision;
    assert_eq!(Vault::open(&path)?.hosts()?, vec![host]);
    let sealed: Vec<u8> =
        db.query_row("SELECT sealed FROM host_telnet WHERE host_id=42", [], |r| {
            r.get(0)
        })?;
    assert_eq!(sealed, [0x12, 0xab, 0xcd]);
    Ok(())
}

#[test]
fn upgrades_v6_telnet_to_inherited_theme_without_changing_encoding_or_credentials() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("vault");
    let db = Connection::open(&path)?;
    for migration in [
        include_str!("../migrations/001_initial.sql"),
        include_str!("../migrations/002_groups.sql"),
        include_str!("../migrations/003_passwords.sql"),
        include_str!("../migrations/004_agent_forwarding.sql"),
        include_str!("../migrations/005_telnet.sql"),
        include_str!("../migrations/006_telnet_encoding.sql"),
    ] {
        db.execute_batch(migration)?;
    }
    db.execute_batch(
        "PRAGMA user_version=6;
        INSERT INTO hosts VALUES(42,'v6','localhost',22,'ops','','',0);
        INSERT INTO host_telnet VALUES(42,2323,'telnet-user',x'12abcd','Big5');",
    )?;
    let vault = Vault::open(&path)?;
    let mut host = vault.hosts()?.remove(0);
    let config = host.profile.telnet.as_mut().unwrap();
    assert_eq!(config.theme, None);
    assert_eq!(
        (
            config.encoding.as_str(),
            config.port,
            config.username.as_str()
        ),
        ("Big5", 2323, "telnet-user")
    );
    config.theme = Some("Termius Dark".into());
    vault.save(Some(host.id), &host.profile)?;
    host.revision = vault.hosts()?[0].revision;
    assert_eq!(Vault::open(&path)?.hosts()?, vec![host]);
    assert_eq!(
        db.query_row(
            "SELECT hex(sealed) FROM host_telnet WHERE host_id=42",
            [],
            |r| r.get::<_, String>(0)
        )?,
        "12ABCD"
    );
    Ok(())
}

#[test]
fn upgrades_v7_preserving_telnet_theme_and_copies_both_protocol_overrides() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("vault");
    let db = Connection::open(&path)?;
    for migration in [
        include_str!("../migrations/001_initial.sql"),
        include_str!("../migrations/002_groups.sql"),
        include_str!("../migrations/003_passwords.sql"),
        include_str!("../migrations/004_agent_forwarding.sql"),
        include_str!("../migrations/005_telnet.sql"),
        include_str!("../migrations/006_telnet_encoding.sql"),
        include_str!("../migrations/007_telnet_theme.sql"),
    ] {
        db.execute_batch(migration)?;
    }
    db.execute_batch(
        "PRAGMA user_version=7;
         INSERT INTO hosts VALUES(42,'v7','localhost',22,'ssh-user','','',0);
         INSERT INTO host_passwords VALUES(42,x'01');
         INSERT INTO host_telnet VALUES(42,2323,'guest',x'02','Big5','Hacker Green');",
    )?;
    let vault = Vault::open(&path)?;
    let mut host = vault.hosts()?.remove(0);
    assert_eq!(host.profile.ssh_theme, None);
    assert_eq!(host.profile.backspace, BackspaceMode::Default);
    assert_eq!(
        host.profile.telnet.as_ref().unwrap().theme.as_deref(),
        Some("Hacker Green")
    );
    host.profile.ssh_theme = Some("Hacker Blue".into());
    host.profile.backspace = BackspaceMode::CtrlH;
    vault.save(Some(host.id), &host.profile)?;
    let copy = vault.duplicate_host(host.id)?;
    host.profile.ssh_theme = None;
    host.profile.backspace = BackspaceMode::Default;
    vault.save(Some(host.id), &host.profile)?;
    let hosts = Vault::open(&path)?.hosts()?;
    assert!(hosts[0].revision > host.revision);
    host.revision = hosts[0].revision;
    assert_eq!(hosts[0], host);
    assert_eq!(hosts[1].id, copy);
    assert_eq!(hosts[1].profile.ssh_theme.as_deref(), Some("Hacker Blue"));
    assert_eq!(hosts[1].profile.backspace, BackspaceMode::CtrlH);
    assert_eq!(hosts[1].profile.telnet, host.profile.telnet);
    for id in [host.id, copy] {
        let secrets: (String, String) = db.query_row(
            "SELECT hex(p.sealed),hex(t.sealed) FROM host_passwords p JOIN host_telnet t USING(host_id) WHERE host_id=?",
            [id.0], |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        assert_eq!(secrets, ("01".into(), "02".into()));
    }
    Ok(())
}

#[test]
fn upgrades_legacy_v9_group_hierarchy_and_preserves_effective_host_settings() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("vault");
    let db = Connection::open(&path)?;
    for migration in [
        include_str!("../migrations/001_initial.sql"),
        include_str!("../migrations/002_groups.sql"),
        include_str!("../migrations/003_passwords.sql"),
        include_str!("../migrations/004_agent_forwarding.sql"),
        include_str!("../migrations/005_telnet.sql"),
        include_str!("../migrations/006_telnet_encoding.sql"),
        include_str!("../migrations/007_telnet_theme.sql"),
        include_str!("../migrations/008_ssh_theme.sql"),
    ] {
        db.execute_batch(migration)?;
    }
    db.execute_batch(
        "ALTER TABLE host_groups ADD COLUMN parent TEXT;
         ALTER TABLE host_groups ADD COLUMN agent_forwarding INTEGER;
         ALTER TABLE host_groups ADD COLUMN ssh_theme TEXT;
         ALTER TABLE hosts ADD COLUMN inherit_forwarding INTEGER NOT NULL DEFAULT 0;
         DROP TRIGGER register_host_group;
         DROP TRIGGER register_changed_group;
         CREATE TRIGGER register_host_group AFTER INSERT ON hosts WHEN NEW.group_name <> '' BEGIN
             INSERT OR IGNORE INTO host_groups(name) VALUES (NEW.group_name);
         END;
         CREATE TRIGGER register_changed_group AFTER UPDATE OF group_name ON hosts WHEN NEW.group_name <> '' BEGIN
             INSERT OR IGNORE INTO host_groups(name) VALUES (NEW.group_name);
         END;
         PRAGMA user_version=9;
         INSERT INTO host_groups VALUES ('Parent',NULL,1,'Hacker Green'),('Child','Parent',NULL,NULL);
         INSERT INTO hosts VALUES
           (41,'Inherited','localhost',2224,'ssh-user','Child','',0,NULL,1),
           (42,'Override','localhost',22,'ssh-user','Child','/tmp/old-key',0,'Hacker Blue',0),
           (43,'Ungrouped','localhost',22,'ssh-user','','',1,NULL,1);
         INSERT INTO host_passwords VALUES(41,x'0102');",
    )?;

    let vault = Vault::open(&path)?;
    let hosts = vault.hosts()?;
    assert_eq!(hosts[0].id, HostId(41));
    assert_eq!(hosts[0].profile.group, "Child");
    assert!(hosts[0].profile.agent_forwarding);
    assert_eq!(hosts[0].profile.ssh_theme.as_deref(), Some("Hacker Green"));
    assert_eq!(hosts[0].profile.backspace, BackspaceMode::Default);
    assert_eq!(vault.ssh_port(HostId(41))?, 2224);
    assert_eq!(hosts[1].id, HostId(42));
    assert!(!hosts[1].profile.agent_forwarding);
    assert_eq!(hosts[1].profile.ssh_theme.as_deref(), Some("Hacker Blue"));
    assert_eq!(
        hosts[1].profile.target.auth.key_path(),
        Some("/tmp/old-key")
    );
    assert!(!hosts[2].profile.agent_forwarding);
    assert_eq!(vault.host_groups()?[0].parent.as_deref(), Some("Parent"));
    let sealed: Vec<u8> = db.query_row(
        "SELECT sealed FROM host_passwords WHERE host_id=41",
        [],
        |r| r.get(0),
    )?;
    assert_eq!(sealed, [1, 2]);
    assert_eq!(Vault::open(&path)?.hosts()?, hosts);
    Ok(())
}

#[test]
fn upgrades_version_15_keys_to_store_public_key_and_certificate() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("vault-v15.sqlite3");
    let vault = Vault::open(&path)?;
    let id = vault.import_private_key_with_algorithm(
        "Legacy Key",
        "private-material",
        Some("Ed25519"),
    )?;
    drop(vault);

    // Roll the table back to the v15 schema while preserving the sealed private key row.
    let db = Connection::open(&path)?;
    db.execute_batch(
        "CREATE TABLE private_keys_v15 (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            label TEXT NOT NULL CHECK (length(trim(label)) > 0),
            sealed BLOB NOT NULL,
            algorithm TEXT
        );
        INSERT INTO private_keys_v15(id, label, sealed, algorithm)
            SELECT id, label, sealed, algorithm FROM private_keys;
        DROP TABLE private_keys;
        ALTER TABLE private_keys_v15 RENAME TO private_keys;
        PRAGMA user_version = 15;",
    )?;
    drop(db);

    let upgraded = Vault::open(&path)?;
    let details = upgraded.key_details(id)?;
    assert_eq!(details.id, id);
    assert_eq!(details.label, "Legacy Key");
    assert_eq!(details.algorithm.as_deref(), Some("Ed25519"));
    assert_eq!(details.private_key.as_str(), "private-material");
    assert!(details.public_key.is_empty());
    assert!(details.certificate.is_empty());

    upgraded.update_key(
        id,
        "Legacy Key",
        "private-material",
        Some("Ed25519"),
        "ssh-ed25519 AAAA",
        "ssh-ed25519-cert-v01@openssh.com AAAA",
    )?;
    let reopened = Vault::open(&path)?.key_details(id)?;
    assert_eq!(reopened.public_key, "ssh-ed25519 AAAA");
    assert_eq!(
        reopened.certificate,
        "ssh-ed25519-cert-v01@openssh.com AAAA"
    );
    Ok(())
}

#[test]
fn rejects_newer_databases_without_modifying_their_schema() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("vault");
    let db = Connection::open(&path)?;
    db.pragma_update(None, "user_version", 77)?;
    assert!(Vault::open(&path).is_err());
    assert_eq!(
        db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))?,
        77
    );
    assert_eq!(
        db.query_row("SELECT count(*) FROM sqlite_schema", [], |r| r
            .get::<_, i64>(0))?,
        0
    );
    Ok(())
}

#[test]
fn host_group_rename_and_cascading_removal_preserve_integrity() -> Result<()> {
    let dir = tempdir()?;
    let vault = Vault::open(&dir.path().join("vault"))?;

    vault.save_host_group(
        &terust_model::HostGroup {
            name: "Cloud".into(),
            parent: None,
            ssh_port: Some(2222),
        },
        false,
    )?;
    vault.save_host_group(
        &terust_model::HostGroup {
            name: "Prod".into(),
            parent: Some("Cloud".into()),
            ssh_port: None,
        },
        false,
    )?;
    vault.save_host_group(
        &terust_model::HostGroup {
            name: "Standalone".into(),
            parent: None,
            ssh_port: None,
        },
        false,
    )?;

    let prod_host = terust_model::HostProfile {
        label: "web-01".into(),
        agent_forwarding: false,
        host_chain: Vec::new(),
        ssh_theme: None,
        backspace: Default::default(),
        telnet: None,
        group: "Prod".into(),
        target: terust_model::SshTarget {
            endpoint: Endpoint {
                address: "web.example.test".into(),
                port: 2222,
            },
            username: "deploy".into(),
            auth: Authentication::Password,
        },
    };
    let prod_id = vault.save(None, &prod_host)?;
    let mut keep_host = prod_host.clone();
    keep_host.label = "keep-01".into();
    keep_host.group = "Standalone".into();
    keep_host.target.endpoint.address = "keep.example.test".into();
    let keep_id = vault.save(None, &keep_host)?;

    // Reject cycles, duplicate targets, and missing parents.
    assert!(
        vault
            .update_host_group(
                "Cloud",
                &terust_model::HostGroup {
                    name: "Cloud".into(),
                    parent: Some("Prod".into()),
                    ssh_port: Some(2222),
                },
            )
            .is_err()
    );
    assert!(
        vault
            .update_host_group(
                "Cloud",
                &terust_model::HostGroup {
                    name: "Standalone".into(),
                    parent: None,
                    ssh_port: Some(2222),
                },
            )
            .is_err()
    );
    assert!(
        vault
            .update_host_group(
                "Cloud",
                &terust_model::HostGroup {
                    name: "Cloud".into(),
                    parent: Some("DoesNotExist".into()),
                    ssh_port: Some(2222),
                },
            )
            .is_err()
    );

    // Rename parent group: child parent pointer and inherited SSH port remain intact.
    vault.update_host_group(
        "Cloud",
        &terust_model::HostGroup {
            name: "Infrastructure".into(),
            parent: None,
            ssh_port: Some(2200),
        },
    )?;
    assert_eq!(vault.group_ssh_port("Prod")?, 2200);

    // Rename leaf group: host group reference follows atomically.
    vault.update_host_group(
        "Prod",
        &terust_model::HostGroup {
            name: "Production".into(),
            parent: Some("Infrastructure".into()),
            ssh_port: None,
        },
    )?;
    let hosts = vault.hosts()?;
    assert_eq!(
        hosts
            .iter()
            .find(|h| h.id == prod_id)
            .unwrap()
            .profile
            .group,
        "Production"
    );
    assert_eq!(vault.group_ssh_port("Production")?, 2200);

    // Removing the parent deletes nested subgroups and their hosts, preserving unrelated groups.
    vault.remove_host_group("Infrastructure")?;
    assert_eq!(vault.groups()?, vec!["Standalone"]);
    let remaining_hosts = vault.hosts()?;
    assert_eq!(remaining_hosts.len(), 1);
    assert_eq!(remaining_hosts[0].id, keep_id);
    assert!(vault.remove_host_group("Infrastructure").is_err());
    Ok(())
}

#[test]
fn terminal_settings_persist_and_migrate_from_v16() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("vault.db");
    // Open once to build current schema, then simulate an existing v16 database without terminal_settings.
    {
        let _ = Vault::open(&path)?;
        let db = Connection::open(&path)?;
        db.execute_batch(
            "DROP TABLE terminal_settings;
             PRAGMA user_version = 16;",
        )?;
    }
    let vault = Vault::open(&path)?;
    assert_eq!(
        vault.terminal_settings()?,
        terust_model::TerminalSettings::default()
    );
    let custom = terust_model::TerminalSettings {
        theme: "Dracula".into(),
        font_family: "Menlo".into(),
        font_size: 16,
        brighten_bold_text: true,
        option_is_meta: true,
        right_click_to_paste: true,
    };
    vault.save_terminal_settings(&custom)?;
    drop(vault);

    let reopened = Vault::open(&path)?;
    assert_eq!(reopened.terminal_settings()?, custom);
    Ok(())
}

#[test]
fn mcp_v31_upgrade_keeps_direct_grants_and_never_infers_chain_access() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("v31.sqlite");
    let db = Connection::open(&path)?;
    seed_v18(&db)?;
    db.execute_batch(concat!(
        include_str!("../migrations/019_sync.sql"),
        include_str!("../migrations/020_desktop.sql"),
        include_str!("../migrations/021_snippet_packages.sql"),
        include_str!("../migrations/022_session_logs.sql"),
        include_str!("../migrations/023_mcp.sql"),
        include_str!("../migrations/023_mcp_bindings.sql"),
        include_str!("../migrations/024_host_versions.sql"),
        include_str!("../migrations/025_activity.sql"),
        include_str!("../migrations/026_recent_connections.sql"),
        include_str!("../migrations/027_mcp_results.sql"),
        include_str!("../migrations/028_mcp_runtime.sql"),
        "ALTER TABLE mcp_runtime ADD COLUMN http INTEGER NOT NULL DEFAULT 0;",
        include_str!("../migrations/029_mcp_http.sql"),
        include_str!("../migrations/030_mcp_tasks.sql"),
        include_str!("../migrations/031_host_chaining.sql"),
        "UPDATE mcp_state SET enabled=1;
         INSERT INTO mcp_clients VALUES(2,'Demo',X'1234',X'9876');
         INSERT INTO hosts(id,label,address,port,username,group_name,key_path)
         VALUES(10,'Target','target.test',22,'qa','','');
         INSERT INTO host_chain VALUES(10,0,9);
         INSERT INTO known_hosts VALUES('example.test',22,'jump'),('target.test',22,'target');
         PRAGMA user_version=31;"
    ))?;
    db.execute(
        "INSERT INTO mcp_grants(id,client,host,address,port,fingerprint,policy)
         VALUES(1,2,9,'example.test',22,'jump',?)",
        [r#"{"access":"ask","snippets":{},"files":"disabled","root":"","logs":false,"group":null}"#],
    )?;
    let vault = Vault::open(&path)?;
    let direct = vault.mcp_grants(2)?;
    assert_eq!(direct.len(), 1);
    assert_eq!(direct[0].host.id, HostId(9));
    let mut targets = vault.mcp_targets()?;
    targets.retain(|(host, _)| host.id == HostId(10));
    assert_eq!(targets[0].0.profile.host_chain, [HostId(9)]);
    vault.grant_mcp(2, &targets, &direct[0].policy)?;
    let grants = Vault::open(&path)?.mcp_grants(2)?;
    assert_eq!(grants.len(), 2);
    assert!(grants.contains(&direct[0]));
    let chain = grants.iter().find(|g| g.host.id == HostId(10)).unwrap();
    assert_eq!(chain.jumps[0].fingerprint, "jump");
    Ok(())
}

#[test]
fn existing_v32_can_open_without_local_ssh_options() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("v32.sqlite");
    drop(Vault::open(&path)?);
    Connection::open(&path)?.execute_batch(
        "DROP TABLE host_ssh_options;
         INSERT INTO hosts(id,label,address,port,username,group_name,key_path)
         VALUES(7,'Old','legacy.test',2222,'qa','','');
         INSERT INTO known_hosts VALUES('legacy.test',2222,'pin');
         PRAGMA user_version=32;",
    )?;
    for _ in 0..2 {
        let vault = Vault::open(&path)?;
        let login = vault.login(HostId(7))?;
        assert!(login.credentials.options == Default::default());
        assert_eq!(
            vault
                .fingerprint(&login.host.profile.target.endpoint)?
                .as_deref(),
            Some("pin")
        );
        assert_eq!(
            Connection::open(&path)?
                .pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))?,
            32
        );
    }
    Ok(())
}

#[test]
fn host_chaining_upgrades_v30_without_changing_existing_hosts() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("v30.sqlite");
    drop(Vault::open(&path)?);
    Connection::open(&path)?.execute_batch(
        "DROP TABLE host_chain;
         INSERT INTO hosts(id,label,address,port,username,group_name,key_path)
         VALUES(7,'Old','legacy.test',2222,'qa','','');
         INSERT INTO known_hosts VALUES('legacy.test',2222,'pin');
         PRAGMA user_version=30;",
    )?;
    let vault = Vault::open(&path)?;
    let mut profile = vault.login(HostId(7))?.host.profile;
    assert!(profile.host_chain.is_empty());
    assert_eq!(
        vault.fingerprint(&profile.target.endpoint)?.as_deref(),
        Some("pin")
    );
    let jump = vault.duplicate_host(HostId(7))?;
    profile.host_chain.push(jump);
    vault.save(Some(HostId(7)), &profile)?;
    drop(vault);
    assert_eq!(Vault::open(&path)?.login(HostId(7))?.host.profile, profile);
    Ok(())
}

#[test]
fn upgrade_v29_keeps_ungrouped_activity() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("vault.sqlite3");
    drop(Vault::open(&path)?);
    Connection::open(&path)?.execute_batch("DROP TABLE mcp_audit_tasks;
        DROP TABLE mcp_command_previews;
        INSERT INTO mcp_audit(client,host,operation,outcome,duration,grant_id) VALUES(4,5,'exec','success',11,6);
        PRAGMA user_version=29;")?;
    for _ in 0..2 {
        let rows = Vault::open(&path)?.recent_activity()?;
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].duration, 11);
        assert!(rows[0].task.is_none() && rows[0].command.is_none());
    }
    Ok(())
}

#[test]
fn mcp_upgrade_v22_keeps_logs_and_defaults_to_no_access() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("v22.db");
    let db = Connection::open(&path)?;
    seed_v18(&db)?;
    db.execute_batch(concat!(
        include_str!("../migrations/019_sync.sql"),
        include_str!("../migrations/020_desktop.sql"),
        include_str!("../migrations/021_snippet_packages.sql"),
        include_str!("../migrations/022_session_logs.sql"),
        "INSERT INTO session_logs(kind,event,ended) VALUES('SSH','Closed',unixepoch());
         INSERT INTO desktop_preferences VALUES(1,'{\"session_logs\":true}');
         PRAGMA user_version=22;"
    ))?;
    drop(db);
    for _ in 0..2 {
        let vault = Vault::open(&path)?;
        assert!(!vault.mcp_enabled()?);
        assert!(vault.mcp_clients()?.is_empty());
        assert!(vault.mcp_log_epoch()?.is_some());
        assert_eq!(vault.session_logs()?[0].event, "Closed");
        assert_eq!(vault.hosts()?[0].profile.label, "Before");
    }
    Ok(())
}

#[test]
fn logs_upgrade_from_v21_preserves_each_unpaired_event() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("v21.db");
    let db = Connection::open(&path)?;
    seed_v18(&db)?;
    db.execute_batch(concat!(
        include_str!("../migrations/019_sync.sql"),
        include_str!("../migrations/020_desktop.sql"),
        include_str!("../migrations/021_snippet_packages.sql"),
        "INSERT INTO connection_events VALUES(41,123,'SSH','Connected'),(45,124,'SSH','Closed');
        PRAGMA user_version=21;"
    ))?;
    drop(db);
    for _ in 0..2 {
        let vault = Vault::open(&path)?;
        let rows = vault.session_logs()?;
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[0].created, rows[0].event.as_str()), (124, "Closed"));
        assert_eq!(rows[1].ended, Some(123));
        assert!(vault.session_output(rows[0].id)?.is_none());
    }
    Ok(())
}

#[test]
fn snippets_upgrade_from_v20_without_changing_ids_or_scripts() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("v20.db");
    let db = Connection::open(&path)?;
    seed_v18(&db)?;
    db.execute_batch(concat!(
        include_str!("../migrations/019_sync.sql"),
        include_str!("../migrations/020_desktop.sql"),
        "INSERT INTO snippets VALUES(47,'legacy','echo one'||char(10)||'echo two');
         INSERT INTO sync_ids VALUES('snippet',47,'snippet:legacy');
         PRAGMA user_version=20;"
    ))?;
    drop(db);
    let vault = Vault::open(&path)?;
    let item = &vault.snippets()?[0];
    assert_eq!(item.id, 47);
    assert_eq!(item.label, "legacy");
    assert_eq!(item.script, "echo one\necho two");
    assert!(item.package.is_none() && item.targets.is_empty());
    assert!(vault.snippet_packages()?.is_empty());
    assert!(vault.snapshot(false)?.contains_key("snippet:legacy"));
    let package = vault.save_snippet_package(None, "Migrated")?;
    vault.save_snippet_details(
        Some(47),
        &item.label,
        &item.script,
        Some(package),
        &[HostId(9)],
    )?;
    drop(vault);
    let reopened = Vault::open(&path)?;
    assert_eq!(reopened.snippets()?[0].package, Some(package));
    assert_eq!(reopened.snippets()?[0].targets, [HostId(9)]);
    Ok(())
}

#[test]
fn desktop_preferences_preserve_v19_terminal_settings() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("old.db");
    let db = Connection::open(&path)?;
    db.execute_batch(include_str!("../migrations/017_terminal_settings.sql"))?;
    db.execute_batch("INSERT INTO terminal_settings(id,theme,font_size) VALUES(1,'Dracula',17); PRAGMA user_version=19;")?;
    drop(db);
    let vault = Vault::open(&path)?;
    assert_eq!(vault.terminal_settings()?.theme, "Dracula");
    assert_eq!(vault.terminal_settings()?.font_size, 17);
    assert!(!vault.terminal_settings()?.option_is_meta);
    assert!(vault.desktop_preferences()?.is_none());
    vault.save_desktop_preferences(r#"{"theme":"Dark"}"#)?;
    vault.record_connection_event("SSH", "Connected")?;
    drop(vault);
    let reopened = Vault::open(&path)?;
    assert_eq!(
        reopened.desktop_preferences()?.as_deref(),
        Some(r#"{"theme":"Dark"}"#)
    );
    assert_eq!(reopened.connection_events()?.len(), 1);
    reopened.clear_connection_events()?;
    assert!(reopened.connection_events()?.is_empty());
    Ok(())
}
