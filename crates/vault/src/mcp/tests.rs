use super::*;
use std::path::Path;
use terust_model::{Authentication, Endpoint, HostProfile, KnownHosts, SshTarget};
fn fixture() -> Result<Vault> {
    let v = Vault::open(Path::new(":memory:"))?;
    let p = HostProfile {
        label: "Test".into(),
        group: String::new(),
        agent_forwarding: false,
        host_chain: Vec::new(),
        ssh_theme: None,
        telnet: None,
        backspace: Default::default(),
        target: SshTarget {
            username: "test".into(),
            auth: Authentication::Password,
            endpoint: Endpoint {
                address: "fixture.invalid".into(),
                port: 22,
            },
        },
    };
    v.save(None, &p)?;
    v.enable_mcp(true)?;
    Ok(v)
}
#[test]
fn task_metadata_is_local_and_previews_follow_transcript_lifetime() -> Result<()> {
    let v = fixture()?;
    let old: TaskContext =
        serde_json::from_str(r#"{"group":null,"name":"old","job":1,"started_ms":123}"#)?;
    assert_eq!(old.retry_key, None);
    let task = TaskContext {
        group: Some([1; 32]),
        retry_key: Some([2; 32]),
        name: Some("private-task-name".into()),
        job: 42,
        started_ms: 400,
    };
    let record = |output| {
        v.mcp_record_task(
            Record {
                client: 1,
                host: 2,
                host_label: "test",
                grant_id: 3,
                operation: "exec",
                outcome: "success",
                error: None,
                exit_code: Some(0),
                duration: 1,
                output,
            },
            Some(&task),
        )
    };
    record(None)?;
    let first = v.recent_activity()?.remove(0);
    assert_eq!(first.task.as_ref(), Some(&task));
    assert!(first.command.is_none());
    v.save_desktop_preferences(r#"{"session_logs":true}"#)?;
    let epoch = v.mcp_log_epoch()?.unwrap();
    let output = || {
        Some((
            epoch,
            LogInfo {
                scope: "mcp:3".into(),
                ..Default::default()
            },
            "$ echo private-command\noutput",
        ))
    };
    record(output())?;
    let latest = v.recent_activity()?.remove(0);
    assert_eq!(latest.command.as_deref(), Some("echo private-command"));
    assert!(!serde_json::to_string(&latest)?.contains("private-"));
    assert!(
        v.mcp_history(Some(3))?
            .iter()
            .all(|a| a.task.is_none() && a.command.is_none())
    );
    for table in ["mcp_command_previews", "mcp_audit_tasks"] {
        let bytes: Vec<u8> =
            v.db()?
                .query_row(&format!("SELECT sealed FROM {table} LIMIT 1"), [], |row| {
                    row.get(0)
                })?;
        assert!(!String::from_utf8_lossy(&bytes).contains("private-"));
    }
    v.clear_connection_events()?;
    record(output())?;
    assert!(
        v.recent_activity()?
            .iter()
            .all(|a| a.command.is_none() && a.task.is_some())
    );
    assert_eq!(
        v.db()?
            .query_row("SELECT count(*) FROM mcp_command_previews", [], |r| r
                .get::<_, i64>(0))?,
        0
    );
    Ok(())
}

#[test]
fn v32_legacy_policy_starts_with_no_tool_reads_and_scope_changes_revoke() -> Result<()> {
    let v = fixture()?;
    let client = v.add_mcp_client("test")?;
    let host = v.hosts()?.remove(0);
    v.trust(&host.profile.target.endpoint, "pin")?;
    let mut policy: Policy = serde_json::from_str(
        r#"{"access":"read_only","snippets":{},"files":"disabled","root":"","logs":false,"group":null}"#,
    )?;
    assert!(policy.queries.disabled());
    assert!(serde_json::to_value(&policy)?.get("queries").is_none());
    let save = |p: &Policy| v.grant_mcp(client.id, &v.mcp_targets()?, p);
    save(&policy)?;
    let first = v.mcp_grants(client.id)?.remove(0);
    policy.queries.docker_logs = true;
    assert!(save(&policy).is_err());
    policy.queries.docker = true;
    policy.queries.git = true;
    assert!(save(&policy).is_err());
    policy.files = Files::Read;
    policy.root = "/srv/checkout".into();
    policy.queries.kubernetes = Some(ClusterReads {
        context: "prod".into(),
        namespace: "--all".into(),
        logs: false,
    });
    assert!(save(&policy).is_err());
    policy.queries.kubernetes.as_mut().unwrap().namespace = "ops".into();
    save(&policy)?;
    let second = v.mcp_grants(client.id)?.remove(0);
    assert_eq!(second.policy, policy);
    assert!(second.credential_epoch > first.credential_epoch);
    policy.queries = QueryAccess::default();
    save(&policy)?;
    assert!(v.mcp_grants(client.id)?[0].credential_epoch > second.credential_epoch);
    Ok(())
}

#[test]
fn local_ssh_options_are_sealed_and_proxy_edits_revoke_routes() -> Result<()> {
    use terust_model::{ProxyKind, SshOptions, SshProxy};
    let v = fixture()?;
    let client = v.add_mcp_client("test")?;
    let host = v.hosts()?.remove(0);
    v.trust(&host.profile.target.endpoint, "pin")?;
    let mut dest = host.profile.clone();
    dest.host_chain.push(host.id);
    let dest = v.save(None, &dest)?;
    let policy = Policy {
        access: Access::Ask,
        ..Default::default()
    };
    v.grant_mcp(client.id, &v.mcp_targets()?, &policy)?;
    assert_eq!(v.mcp_grants(client.id)?.len(), 2);
    let mut options = SshOptions {
        environment: vec![("LC_TEST".into(), "private-value".into())],
        ..Default::default()
    };
    let save = |opts: &SshOptions| {
        let current = v.login(host.id)?.host;
        v.save_reviewed_edit(
            Some((host.id, current.revision)),
            &host.profile,
            crate::HostEdits {
                options: Some(opts),
                ..Default::default()
            },
        )
    };
    save(&options)?;
    assert_eq!(v.mcp_grants(client.id)?.len(), 2);
    let mut reviewed = v.mcp_targets()?;
    reviewed.retain(|(h, _)| h.id == dest);
    options.proxy = Some(SshProxy {
        kind: ProxyKind::Socks5,
        endpoint: Endpoint {
            address: "proxy.invalid".into(),
            port: 1080,
        },
        username: "user".into(),
        password: String::from("private-password").into(),
    });
    save(&options)?;
    assert!(v.mcp_grants(client.id)?.is_empty());
    assert!(v.grant_mcp(client.id, &reviewed, &policy).is_err());
    assert!(v.login(dest)?.credentials.jumps[0].proxy == options.proxy);
    let copy = v.duplicate_host(host.id)?;
    assert!(v.ssh_options(copy)? == options);
    let sealed: Vec<u8> = v.db()?.query_row(
        "SELECT sealed FROM host_ssh_options WHERE host_id=?",
        [host.id.0],
        |r| r.get(0),
    )?;
    assert!(!String::from_utf8_lossy(&sealed).contains("private-"));
    v.db()?.execute(
        "UPDATE host_ssh_options SET sealed=? WHERE host_id=?",
        params![sealed, copy.0],
    )?;
    assert!(v.login(copy).is_err());
    v.remove_host(copy)?;
    assert!(v.ssh_options(copy)? == SshOptions::default());
    options
        .environment
        .push(("LC_TEST".into(), "second".into()));
    assert!(save(&options).is_err());
    assert_eq!(v.ssh_options(host.id)?.environment.len(), 1);
    Ok(())
}

#[test]
fn host_chaining_revokes_direct_access_without_authorizing_the_gateway() -> Result<()> {
    let v = fixture()?;
    let client = v.add_mcp_client("test")?;
    let mut host = v.hosts()?.remove(0);
    v.trust(&host.profile.target.endpoint, "pin")?;
    let policy = Policy {
        access: Access::Ask,
        ..Default::default()
    };
    let direct = v.mcp_targets()?;
    v.grant_mcp(client.id, &direct, &policy)?;
    let jump = v.duplicate_host(host.id)?;
    host.profile.host_chain.push(jump);
    v.save(Some(host.id), &host.profile)?;
    assert!(v.mcp_grants(client.id)?.is_empty());
    assert!(v.grant_mcp(client.id, &direct, &policy).is_err());
    let mut targets = v.mcp_targets()?;
    assert_eq!(targets.len(), 2);
    targets.retain(|(h, _)| h.id == host.id);
    v.grant_mcp(client.id, &targets, &policy)?;
    let grants = v.mcp_grants(client.id)?;
    assert_eq!(grants.len(), 1);
    assert_eq!(grants[0].host.id, host.id);
    assert_eq!(grants[0].jumps[0].id, jump);
    host.profile.host_chain.clear();
    v.save(Some(host.id), &host.profile)?;
    assert!(v.mcp_grants(client.id)?.is_empty());
    assert!(v.grant_mcp(client.id, &targets, &policy).is_err());
    Ok(())
}

#[test]
fn jump_bindings_survive_renames_but_not_route_or_identity_changes() -> Result<()> {
    let v = fixture()?;
    let client = v.add_mcp_client("Chain")?;
    let policy = Policy {
        access: Access::Ask,
        ..Default::default()
    };
    let mut dest = v.hosts()?.remove(0);
    v.trust(&dest.profile.target.endpoint, "destination")?;
    let mut gateway = dest.profile.clone();
    gateway.target.endpoint.port = 2222;
    let first = v.save(None, &gateway)?;
    v.trust(&gateway.target.endpoint, "first")?;
    gateway.target.endpoint.port = 3333;
    let second = v.save(None, &gateway)?;
    dest.profile.host_chain = vec![first, second];
    v.save(Some(dest.id), &dest.profile)?;
    let select = || -> Result<Vec<McpTarget>> {
        let mut targets = v.mcp_targets()?;
        targets.retain(|(h, _)| h.id == dest.id);
        Ok(targets)
    };
    assert!(select()?[0].1.is_none());
    assert!(v.grant_mcp(client.id, &v.mcp_targets()?, &policy).is_err());
    assert!(v.mcp_grants(client.id)?.is_empty());
    v.trust(&gateway.target.endpoint, "second")?;
    let approved = select()?;
    v.grant_mcp(client.id, &approved, &policy)?;
    let before = v.mcp_grants(client.id)?;
    assert_eq!(before[0].jumps[1].fingerprint, "second");
    gateway.label = "New label".into();
    v.save(Some(second), &gateway)?;
    dest.profile.label = "Destination".into();
    v.save(Some(dest.id), &dest.profile)?;
    assert_eq!(v.mcp_grants(client.id)?, before);
    v.save_with_password(Some(second), &gateway, Some("rotate"))?;
    let after = v.mcp_grants(client.id)?;
    assert_ne!(before, after);
    assert_eq!(before[0].id, after[0].id);
    let reviewed = select()?;
    gateway.target.username = "changed".into();
    v.save(Some(second), &gateway)?;
    assert!(v.mcp_grants(client.id)?.is_empty());
    assert!(v.grant_mcp(client.id, &reviewed, &policy).is_err());
    v.grant_mcp(client.id, &select()?, &policy)?;
    dest.profile.host_chain.reverse();
    v.save(Some(dest.id), &dest.profile)?;
    assert!(v.mcp_grants(client.id)?.is_empty());
    Ok(())
}

#[test]
fn jump_inherited_port_change_cannot_revive_an_old_grant() -> Result<()> {
    let v = fixture()?;
    let client = v.add_mcp_client("Port")?;
    let mut group = terust_model::HostGroup {
        name: "jump".into(),
        parent: None,
        ssh_port: Some(2222),
    };
    v.save_host_group(&group, false)?;
    let mut dest = v.hosts()?.remove(0);
    v.trust(&dest.profile.target.endpoint, "destination")?;
    let mut gateway = dest.profile.clone();
    gateway.group = group.name.clone();
    let jump = v.save_host_edit(None, &gateway, true, None, None, None)?;
    gateway.target.endpoint.port = 2222;
    v.trust(&gateway.target.endpoint, "gateway")?;
    dest.profile.host_chain.push(jump);
    v.save(Some(dest.id), &dest.profile)?;
    let mut targets = v.mcp_targets()?;
    targets.retain(|(h, _)| h.id == dest.id);
    let policy = Policy {
        access: Access::Ask,
        ..Default::default()
    };
    v.grant_mcp(client.id, &targets, &policy)?;
    assert_eq!(
        v.mcp_grants(client.id)?[0].jumps[0].target.endpoint.port,
        2222
    );
    group.ssh_port = Some(3333);
    v.update_host_group("jump", &group)?;
    assert!(v.grant_mcp(client.id, &targets, &policy).is_err());
    group.ssh_port = Some(2222);
    v.update_host_group("jump", &group)?;
    assert!(v.mcp_grants(client.id)?.is_empty());
    Ok(())
}

#[test]
fn cosmetic_edits_preserve_grants_but_secret_rotation_invalidates_sessions() -> Result<()> {
    let v = fixture()?;
    let client = v.add_mcp_client("test")?;
    let mut host = v.hosts()?.remove(0);
    v.trust(&host.profile.target.endpoint, "pin")?;
    let policy = Policy {
        access: Access::Ask,
        ..Default::default()
    };
    v.grant_mcp(client.id, &v.mcp_targets()?, &policy)?;
    let get = || -> Result<Grant> { Ok(v.mcp_grants(client.id)?.remove(0)) };
    let original = get()?;
    host.profile.label = "renamed".into();
    host.profile.ssh_theme = Some("Nord".into());
    v.save(Some(host.id), &host.profile)?;
    assert_eq!(original, get()?);
    v.save_with_password(Some(host.id), &host.profile, Some("one"))?;
    let first = get()?;
    assert_ne!(original, first);
    v.save_with_password(Some(host.id), &host.profile, Some("two"))?;
    assert_ne!(first, get()?);
    let key = v.import_private_key("test", "dummy")?;
    host.profile.target.auth = Authentication::ManagedKey { id: key };
    v.save(Some(host.id), &host.profile)?;
    assert!(v.mcp_grants(client.id)?.is_empty());
    v.grant_mcp(client.id, &v.mcp_targets()?, &policy)?;
    let keyed = get()?;
    v.update_key(key, "renamed", "dummy", None, "", "")?;
    assert_eq!(keyed, get()?);
    v.update_key(key, "renamed", "new material", None, "", "")?;
    assert_ne!(keyed, get()?);
    Ok(())
}

#[test]
fn inherited_port_change_never_reactivates_a_stale_grant() -> Result<()> {
    use terust_model::HostGroup;
    let v = fixture()?;
    let mut group = HostGroup {
        name: "outer".into(),
        parent: None,
        ssh_port: Some(22),
    };
    v.save_host_group(&group, false)?;
    v.save_host_group(
        &HostGroup {
            name: "inner".into(),
            parent: Some("outer".into()),
            ssh_port: None,
        },
        false,
    )?;
    let mut host = v.hosts()?.remove(0);
    host.profile.group = "inner".into();
    v.save_host_edit(Some(host.id), &host.profile, true, None, None, None)?;
    v.trust(&host.profile.target.endpoint, "pin")?;
    let client = v.add_mcp_client("agent")?;
    let grant = || {
        v.grant_mcp(
            client.id,
            &v.mcp_targets()?,
            &Policy {
                access: Access::Full,
                ..Default::default()
            },
        )
    };
    grant()?;
    let baseline = v.snapshot(true)?;
    group.ssh_port = Some(2222);
    v.update_host_group("outer", &group)?;
    let changed = v.snapshot(true)?;
    assert!(v.mcp_grants(client.id)?.is_empty());
    group.ssh_port = Some(22);
    v.update_host_group("outer", &group)?;
    assert!(v.mcp_grants(client.id)?.is_empty());
    grant()?;
    v.apply_sync(&baseline, &changed, true, "one")?;
    v.apply_sync(&changed, &baseline, true, "two")?;
    assert!(v.mcp_grants(client.id)?.is_empty());
    Ok(())
}

#[test]
fn audit_labels_are_sealed_immutable_and_independent_of_logs() -> Result<()> {
    let v = fixture()?;
    let host = v.hosts()?.remove(0);
    let revision = v.local_revision();
    let access = v.access_revision()?;
    let record = || {
        v.mcp_record(Record {
            host_label: "private original",
            client: 1,
            host: host.id.0,
            grant_id: 3,
            operation: "exec",
            outcome: "completed",
            error: None,
            exit_code: None,
            duration: 1,
            output: None,
        })
    };
    for _ in 0..105 {
        record()?;
    }
    assert_eq!(v.local_revision(), revision);
    assert_eq!(v.access_revision()?, access);
    assert!(!v.has_logs()?);
    v.remove_host(host.id)?;
    let mut p = host.profile;
    p.label = "replacement".into();
    v.save(None, &p)?;
    let rows = v.recent_activity()?;
    assert_eq!(rows.len(), RECENT_ACTIVITY_LIMIT);
    assert_eq!(rows[0].id, 105);
    assert!(
        rows.iter()
            .all(|a| a.host_label.as_deref() == Some("private original"))
    );
    let sealed: Vec<u8> =
        v.db()?
            .query_row("SELECT source_label FROM mcp_audit WHERE id=105", [], |r| {
                r.get(0)
            })?;
    assert!(!sealed.windows(7).any(|w| w == b"private"));
    v.db()?
        .execute("UPDATE mcp_audit SET source_label=NULL WHERE id=105", [])?;
    assert!(v.recent_activity()?[0].host_label.is_none());
    Ok(())
}

#[test]
fn one_grant_only_loads_the_authorized_host() -> Result<()> {
    let v = fixture()?;
    let c = v.add_mcp_client("bench")?;
    let host = v.hosts()?.remove(0);
    v.trust(&host.profile.target.endpoint, "pin")?;
    v.grant_mcp(
        c.id,
        &v.mcp_targets()?,
        &Policy {
            access: Access::Ask,
            ..Default::default()
        },
    )?;
    for n in [1, 1000, 5000] {
        if n > 1 {
            let count: i64 = v
                .db()?
                .query_row("SELECT count(*) FROM hosts", [], |r| r.get(0))?;
            v.db()?.execute("WITH RECURSIVE n(i) AS (SELECT ?1+1 UNION ALL SELECT i+1 FROM n WHERE i<?2)
                INSERT INTO hosts(id,label,address,port,username,group_name,key_path) SELECT i,'fixture','other.invalid',22,'qa','','' FROM n",params![count,n])?;
        }
        let start = std::time::Instant::now();
        for _ in 0..20 {
            let grants = v.mcp_grants(c.id)?;
            assert_eq!(grants.len(), 1);
            assert_eq!(grants[0].host.id, host.id);
        }
        eprintln!("hosts={n} mean {:?}", start.elapsed() / 20);
    }
    // A non-decodable row outside the grant cannot block the authorized host.
    v.db()?
        .execute("UPDATE hosts SET port=99999 WHERE id=5000", [])?;
    assert_eq!(v.mcp_grants(c.id)?.len(), 1);
    Ok(())
}

#[test]
fn mcp_verification_rechecks_the_observed_host_and_never_replaces_trust() -> Result<()> {
    let v = fixture()?;
    let (host, _) = v.mcp_targets()?.remove(0);
    let ep = &host.profile.target.endpoint;
    assert_eq!(v.mcp_verification_candidate(&host)?, None);
    v.db()?.execute(
        "INSERT INTO sync_fingerprints VALUES(?,?,?)",
        params![ep.address, ep.port, "synced"],
    )?;
    assert!(v.confirm_mcp_host(&host, None, "synced").is_err());
    assert!(v.confirm_mcp_host(&host, Some("synced"), "other").is_err());
    assert_eq!(v.fingerprint(ep)?, None);
    assert_eq!(
        v.mcp_verification_candidate(&host)?.as_deref(),
        Some("synced")
    );
    let mut changed = host.profile.clone();
    changed.target.endpoint.port += 1;
    v.save(Some(host.id), &changed)?;
    assert!(v.confirm_mcp_host(&host, Some("synced"), "synced").is_err());
    assert_eq!(v.fingerprint(ep)?, None);
    let (updated, _) = v.mcp_targets()?.remove(0);
    assert_eq!(v.mcp_verification_candidate(&updated)?, None);
    v.confirm_mcp_host(&updated, None, "new")?;
    assert!(v.confirm_mcp_host(&updated, None, "replacement").is_err());
    assert_eq!(
        v.fingerprint(&changed.target.endpoint)?.as_deref(),
        Some("new")
    );
    Ok(())
}
#[test]
fn grants_require_trust_and_never_follow_target_changes() -> Result<()> {
    let v = fixture()?;
    let c = v.add_mcp_client("QA")?;
    let p = Policy {
        access: Access::Ask,
        ..Default::default()
    };
    let original = v.mcp_targets()?;
    assert!(v.grant_mcp(c.id, &original, &p).is_err());
    v.trust(&original[0].0.profile.target.endpoint, "first")?;
    let reviewed = v.mcp_targets()?;
    v.grant_mcp(c.id, &reviewed, &p)?;
    assert_eq!(v.mcp_grants(c.id)?.len(), 1);
    v.replace_trusted_key(&v.known_hosts()?[0], "second")?;
    assert!(v.mcp_grants(c.id)?.is_empty());
    assert!(v.grant_mcp(c.id, &reviewed, &p).is_err());
    let mut target = v.mcp_targets()?;
    v.grant_mcp(c.id, &target, &p)?;
    target[0].0.profile.target.username = "other".into();
    v.save(Some(target[0].0.id), &target[0].0.profile)?;
    assert!(v.mcp_grants(c.id)?.is_empty());
    Ok(())
}
#[test]
fn log_links_cannot_cross_hosts_or_expose_desktop_sessions() -> Result<()> {
    let v = fixture()?;
    let mut second = v.hosts()?.remove(0).profile;
    second.target.endpoint.address = "second.invalid".into();
    v.save(None, &second)?;
    for host in v.hosts()? {
        v.trust(&host.profile.target.endpoint, "pin")?;
    }
    let client = v.add_mcp_client("QA")?.id;
    let policy = Policy {
        access: Access::Ask,
        logs: true,
        ..Default::default()
    };
    v.grant_mcp(client, &v.mcp_targets()?, &policy)?;
    let grants = v.mcp_grants(client)?;
    let (source, other) = (&grants[0], &grants[1]);
    v.save_desktop_preferences(r#"{"session_logs":true}"#)?;
    let info = LogInfo {
        scope: format!("mcp:{}", source.id),
        ..Default::default()
    };
    v.mcp_record(Record {
        host_label: "Test",
        client,
        host: source.host.id.0,
        grant_id: source.id,
        operation: "exec",
        outcome: "completed",
        error: None,
        exit_code: None,
        duration: 1,
        output: Some((v.mcp_log_epoch()?.unwrap(), info.clone(), "private")),
    })?;
    let id = v.mcp_logs(client, source, 0)?.0[0].id;
    assert!(v.mcp_logs(client, other, 0)?.0.is_empty());
    assert!(v.mcp_log(client, other, id, LogAction::Read).is_err());
    // Even a mismatched audit link must not override the encrypted scope.
    v.db()?.execute(
        "UPDATE mcp_audit SET grant_id=?,host=? WHERE log=?",
        params![other.id, other.host.id.0, id],
    )?;
    assert!(v.mcp_log(client, other, id, LogAction::Read).is_err());
    assert!(v.mcp_log(client, source, id, LogAction::Read).is_err());
    let desktop = v.begin_session_log("SSH", &info)?;
    v.finish_session_log(desktop, "closed", Some("desktop"))?;
    v.db()?.execute(
        "UPDATE mcp_audit SET grant_id=?,host=?,log=? WHERE log=?",
        params![source.id, source.host.id.0, desktop, id],
    )?;
    assert!(v.mcp_logs(client, source, 0)?.0.is_empty());
    assert!(v.mcp_log(client, source, desktop, LogAction::Read).is_err());
    Ok(())
}

#[test]
fn grant_logs_page_past_activity_and_recheck_access_on_every_edit() -> Result<()> {
    let v = fixture()?;
    let host = v.hosts()?.remove(0);
    v.trust(&host.profile.target.endpoint, "pin")?;
    let client = v.add_mcp_client("QA")?.id;
    let other = v.add_mcp_client("Peer")?.id;
    let policy = Policy {
        access: Access::Ask,
        logs: true,
        ..Default::default()
    };
    v.grant_mcp(client, &v.mcp_targets()?, &policy)?;
    let grant = v.mcp_grants(client)?.remove(0);
    v.save_desktop_preferences(r#"{"session_logs":true}"#)?;
    let epoch = v.mcp_log_epoch()?.unwrap();
    let record = |body: &str| {
        v.mcp_record(Record {
            host_label: "Test",
            client,
            host: host.id.0,
            grant_id: grant.id,
            operation: "exec",
            outcome: "completed",
            error: None,
            exit_code: None,
            duration: 1,
            output: Some((
                epoch,
                LogInfo {
                    scope: format!("mcp:{}", grant.id),
                    ..Default::default()
                },
                body,
            )),
        })
    };
    record("old output")?;
    let id = v.mcp_logs(client, &grant, 0)?.0[0].id;
    let access = |action| v.mcp_log(client, &grant, id, action);
    assert!(access(LogAction::Comment("not saved")).is_err());
    access(LogAction::Bookmark(true))?;
    for _ in 0..100 {
        record("new output")?;
    }
    let (page, next) = v.mcp_logs(client, &grant, 0)?;
    assert_eq!(page.len(), 100);
    assert!(page.windows(2).all(|p| p[0].id > p[1].id));
    assert_eq!(next, Some(page[99].id));
    record("concurrent insert")?;
    access(LogAction::Comment("saved note"))?;
    let (last, end) = v.mcp_logs(client, &grant, next.unwrap())?;
    assert_eq!(last.len(), 1);
    assert_eq!(last[0].id, id);
    assert_eq!(last[0].info.comment, "saved note");
    assert!(end.is_none());
    assert_eq!(access(LogAction::Read)?.unwrap().as_str(), "old output");
    assert!(
        v.mcp_log(other, &grant, id, LogAction::Bookmark(false))
            .is_err()
    );
    assert!(v.mcp_logs(client, &grant, -1).is_err());
    v.grant_mcp(
        client,
        &v.mcp_targets()?,
        &Policy {
            logs: false,
            ..policy.clone()
        },
    )?;
    assert!(access(LogAction::Read).is_err());
    assert!(access(LogAction::Comment("denied")).is_err());
    v.grant_mcp(client, &v.mcp_targets()?, &policy)?;
    // Restoring permission allows access to the same grant's history using
    // a fresh snapshot. It must not resurrect an in-flight stale edit.
    assert!(access(LogAction::Bookmark(false)).is_err());
    let refreshed = v.mcp_grants(client)?.remove(0);
    assert_eq!(refreshed.id, grant.id);
    let access = |action| v.mcp_log(client, &refreshed, id, action);
    assert_eq!(access(LogAction::Read)?.unwrap().as_str(), "old output");
    access(LogAction::Bookmark(false))?;
    assert!(access(LogAction::Read).is_err());
    let (page, end) = v.mcp_logs(client, &refreshed, 0)?;
    assert_eq!(page.len(), 100);
    assert!(end.is_none());
    let recent = page[0].id;
    v.grant_mcp(client, &v.mcp_targets()?, &Policy::default())?;
    v.grant_mcp(client, &v.mcp_targets()?, &policy)?;
    let replacement = v.mcp_grants(client)?.remove(0);
    assert_ne!(grant.id, replacement.id);
    assert!(v.mcp_logs(client, &grant, 0).is_err());
    assert!(v.mcp_logs(client, &refreshed, 0).is_err());
    assert!(v.mcp_logs(client, &replacement, 0)?.0.is_empty());
    assert!(
        v.mcp_log(client, &replacement, recent, LogAction::Read)
            .is_err()
    );
    Ok(())
}

#[test]
fn activity_keeps_recent_encrypted_transcripts_and_older_bookmarks() -> Result<()> {
    let v = fixture()?;
    let before = v.snapshot(true)?;
    let client = v.add_mcp_client("Test")?;
    let host = v.hosts()?[0].id.0;
    let write = |epoch, n: usize| -> Result<()> {
        let grant = (n % 2) as i64 + 1;
        let info = LogInfo {
            scope: format!("mcp:{grant}"),
            host: "private name".into(),
            detail: "ssh, test, exec".into(),
            ..Default::default()
        };
        v.mcp_record(Record {
            host_label: "private name",
            client: client.id,
            host,
            grant_id: grant,
            operation: "exec",
            outcome: "completed",
            error: None,
            exit_code: None,
            duration: if n == 101 { 90_000 } else { 1 },
            output: Some((epoch, info, &format!("$ private-command {n}"))),
        })
    };
    write(0, 0)?;
    assert!(!v.has_logs()?);
    v.save_desktop_preferences(r#"{"session_logs":true}"#)?;
    let epoch = v.mcp_log_epoch()?.unwrap();
    write(epoch, 1)?;
    let first = v.mcp_history(None)?.remove(0);
    let bookmark = first.log.unwrap();
    v.set_log_saved(bookmark, true)?;
    for n in 2..=102 {
        write(epoch, n)?;
    }
    let logs = v.session_logs()?;
    assert_eq!(logs.len(), 101);
    let rows = v.mcp_history(None)?;
    for (i, audit) in rows.iter().take(100).enumerate() {
        let (info, text) = v.mcp_transcript(audit)?.unwrap();
        assert_eq!(info.host, "private name");
        assert_eq!(*text, format!("$ private-command {}", 102 - i));
    }
    assert_eq!(rows[100].log, None);
    assert_eq!(rows[101].log, Some(bookmark));
    let mut wrong = rows[0].clone();
    wrong.log = rows[1].log;
    assert!(v.mcp_transcript(&wrong)?.is_none());
    let (metadata, output): (Vec<u8>, Vec<u8>) = v.db()?.query_row(
        "SELECT metadata,transcript FROM session_logs WHERE id=?",
        [bookmark],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    for bytes in [metadata, output] {
        assert!(!bytes.windows(7).any(|w| w == b"private"));
    }
    let ssh = v.begin_session_log(
        "SSH",
        &LogInfo {
            scope: "ssh:test".into(),
            ..Default::default()
        },
    )?;
    v.end_session_log(ssh, "Closed")?;
    assert_eq!(v.session_logs()?.len(), 102);
    v.set_log_saved(bookmark, false)?;
    assert!(v.mcp_transcript(&first)?.is_none());
    assert_eq!(v.session_logs()?.len(), 101);
    assert!(before == v.snapshot(true)?);
    v.clear_connection_events()?;
    assert!(v.mcp_transcript(&rows[0])?.is_none());
    assert!(v.mcp_history(None)?.iter().all(|a| a.log.is_none()));
    Ok(())
}

#[test]
fn snapshot_unlocks_once_and_ignores_local_writes() -> Result<()> {
    use crate::passwords::KEY_LOOKUPS;
    let v = fixture()?;
    let profile = v.hosts()?.remove(0).profile;
    for i in 0..12 {
        let key = v.import_private_key(&format!("test-{i}"), "fixture material")?;
        let mut p = profile.clone();
        p.target.auth = Authentication::ManagedKey { id: key };
        let id = v.save_host_edit(
            None,
            &p,
            false,
            Some("password"),
            None,
            Some(&["work".into()]),
        )?;
        v.save_snippet_details(None, "script", "date", None, &[id])?;
    }
    KEY_LOOKUPS.set(0);
    let snapshot = v.snapshot(true)?;
    assert_eq!(KEY_LOOKUPS.get(), 1);
    KEY_LOOKUPS.set(0);
    v.snapshot(false)?;
    assert_eq!(KEY_LOOKUPS.get(), 0);
    let revision = v.local_revision();
    v.save_desktop_preferences("{}")?;
    v.add_mcp_client("local")?;
    assert_eq!(revision, v.local_revision());
    let other = Vault::open(Path::new(":memory:"))?;
    other.apply_sync(&Default::default(), &snapshot, true, "test")?;
    assert!(snapshot == other.snapshot(true)?);
    v.save_snippet(None, "trigger", "date")?;
    assert_ne!(revision, v.local_revision());
    Ok(())
}

#[test]
fn agent_access_does_not_sync_or_restore_cleared_output() -> Result<()> {
    let v = fixture()?;
    v.trust(&v.hosts()?[0].profile.target.endpoint, "first")?;
    let before = v.snapshot(true)?;
    let client = v.add_mcp_client("QA")?;
    let token = v.mcp_token(&client)?;
    assert!(v.authenticate_mcp("QA").is_err());
    assert_eq!(v.authenticate_mcp(&token)?, client);
    let data: Vec<u8> = v
        .db()?
        .query_row("SELECT sealed FROM mcp_clients", [], |r| r.get(0))?;
    assert!(!data.windows(token.len()).any(|x| x == token.as_bytes()));
    v.grant_mcp(
        client.id,
        &v.mcp_targets()?,
        &Policy {
            access: Access::Full,
            ..Default::default()
        },
    )?;
    let g = v.mcp_grants(client.id)?.pop().unwrap();
    v.save_desktop_preferences(r#"{"session_logs":true}"#)?;
    let epoch = v.mcp_log_epoch()?.unwrap();
    v.clear_connection_events()?;
    v.mcp_record(Record {
        host_label: "fixture",
        client: client.id,
        host: g.host.id.0,
        grant_id: g.id,
        operation: "exec",
        outcome: "completed",
        error: None,
        exit_code: None,
        duration: 2,
        output: Some((epoch, Default::default(), "stale")),
    })?;
    assert!(!v.has_logs()?);
    assert!(v.snapshot(true)? == before);
    v.enable_mcp(false)?;
    assert!(v.authenticate_mcp(&token).is_err());
    v.enable_mcp(true)?;
    v.revoke_mcp_client(client.id)?;
    assert!(v.authenticate_mcp(&token).is_err());
    assert!(v.mcp_grants(client.id)?.is_empty());
    Ok(())
}
