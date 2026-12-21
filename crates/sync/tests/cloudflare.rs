use anyhow::Result;
use std::path::Path;
use terust_model::{
    Authentication, Endpoint, ForwardProfile, ForwardTarget, HostProfile, KnownHosts, SshTarget,
    TelnetConfig,
};
use terust_sync::{Action, Choice, Engine};
use terust_vault::Vault;

fn demo(v: &Vault) -> Result<()> {
    let key = v.import_private_key("synthetic key", "QA-private-key")?;
    let host = HostProfile {
        label: "QA-device".into(),
        agent_forwarding: false,
        host_chain: Vec::new(),
        ssh_theme: None,
        backspace: Default::default(),
        telnet: Some(TelnetConfig {
            theme: None,
            encoding: "UTF-8".into(),
            port: 2323,
            username: "qa".into(),
        }),
        group: "lab".into(),
        target: SshTarget {
            endpoint: Endpoint {
                address: "localhost".into(),
                port: 22,
            },
            username: "qa".into(),
            auth: Authentication::ManagedKey { id: key },
        },
    };
    let id = v.save_host_edit(
        None,
        &host,
        true,
        Some("QA-password"),
        Some("QA-telnet"),
        Some(&["test".into()]),
    )?;
    v.save_snippet(None, "probe", "echo QA-snippet")?;
    v.trust(&host.target.endpoint, "SHA256:QA-test")?;
    for target in [
        ForwardTarget::Dynamic,
        ForwardTarget::Remote(host.target.endpoint.clone()),
        ForwardTarget::Local(host.target.endpoint),
    ] {
        v.save_forward(
            None,
            &ForwardProfile {
                label: "lab".into(),
                host: Some(id),
                bind: "127.0.0.1:10002".parse()?,
                target,
            },
        )?;
    }
    Ok(())
}

#[test]
fn snippet_packages_and_targets_remap_across_devices() -> Result<()> {
    let a = Vault::open(Path::new(":memory:"))?;
    let b = Vault::open(Path::new(":memory:"))?;
    demo(&a)?;
    let host = a.hosts()?[0].id;
    let item = a.snippets()?[0].clone();
    let old = a.snapshot(false)?;
    let package = a.save_snippet_package(None, "Lab")?;
    let legacy = serde_json::to_string(&old)?;
    assert!(!legacy.contains("\"targets\""));
    a.save_snippet_details(
        Some(item.id),
        &item.label,
        &item.script,
        Some(package),
        &[host],
    )?;
    let snapshot = a.snapshot(false)?;
    let local = b.save_snippet_package(None, "local")?;
    let local_script = b.save_snippet(None, "local", "pwd")?;
    b.remove_snippets(&[local_script], &[local])?;
    b.apply_sync(&b.snapshot(false)?, &snapshot, false, "test")?;
    let copy = b.snippets()?[0].clone();
    assert_ne!(copy.id, item.id);
    assert_ne!(copy.package, Some(package));
    assert_eq!(copy.package, Some(b.snippet_packages()?[0].id));
    assert_eq!(copy.targets, [b.hosts()?[0].id]);
    assert!(b.snapshot(false)? == snapshot);
    assert!(
        b.save_snippet_details(Some(copy.id), "changed", "date", Some(98765), &[])
            .is_err()
    );
    assert_eq!(b.snippets()?, [copy]);
    b.apply_sync(&snapshot, &old, false, "test")?;
    assert!(b.snippet_packages()?.is_empty());
    assert!(b.snippets()?[0].targets.is_empty());
    Ok(())
}

#[test]
fn portable_export_rekeys_and_keeps_local_trust_separate() -> Result<()> {
    for credentials in [false, true] {
        let a = Vault::open(Path::new(":memory:"))?;
        let b = Vault::open(Path::new(":memory:"))?;
        demo(&a)?;
        let data = a.snapshot(credentials)?;
        let wire = serde_json::to_string(&data)?;
        assert_eq!(wire.contains("QA-password"), credentials);
        assert_eq!(wire.contains("QA-private-key"), credentials);
        let empty = b.snapshot(credentials)?;
        b.apply_sync(&empty, &data, credentials, "test")?;
        let host = b.hosts()?.pop().unwrap();
        assert!(b.known_hosts()?.is_empty());
        assert!(b.fingerprint(&host.profile.target.endpoint)?.is_none());
        assert_eq!(b.forwards()?.len(), 3);
        assert!(
            b.forwards()?
                .iter()
                .all(|f| f.profile.host == Some(host.id))
        );
        assert_eq!(b.keys()?.len(), usize::from(credentials));
        if credentials {
            assert_eq!(b.password(host.id)?.unwrap().as_str(), "QA-password");
            assert_eq!(b.telnet_password(host.id)?.unwrap().as_str(), "QA-telnet");
            assert_eq!(
                b.key_details(host.profile.target.auth.key_id().unwrap())?
                    .private_key
                    .as_str(),
                "QA-private-key"
            );
        }
        b.save_snippet(None, "extra", "date")?;
        assert!(b.apply_sync(&data, &empty, credentials, "second").is_err());
        assert_eq!(b.snippets()?.len(), 2);
        let updated = b.snapshot(credentials)?;
        b.apply_sync(&updated, &empty, credentials, "third")?;
        assert!(b.hosts()?.is_empty() && b.forwards()?.is_empty());
    }
    Ok(())
}

#[test]
fn group_changes_cannot_redirect_local_only_credentials() -> Result<()> {
    let db = Vault::open(Path::new(":memory:"))?;
    demo(&db)?;
    let before = db.snapshot(false)?;
    let mut redirected = before.clone();
    redirected.insert(
        "group:lab".into(),
        terust_vault::sync::Record::Group {
            parent: None,
            port: Some(8022),
        },
    );
    let error = db
        .apply_sync(&before, &redirected, false, "not committed")
        .unwrap_err();
    assert!(error.to_string().contains("Review local credentials"));
    assert!(db.snapshot(false)? == before);
    assert!(db.sync_state()?.is_none());
    Ok(())
}

#[test]
#[ignore = "requires disposable local D1. Run node sync-server/cloudflare/test.mjs"]
fn sync_two_devices_with_worker() -> Result<()> {
    let url = std::env::var("TERUST_TEST_INVITATION")?;
    assert!(url.starts_with("http://127.0.0.1:"));
    // Linux CI has a disposable Secret Service. Also exercise the persisted
    // identity and local encryption key after pairing, without a real vault.
    let disk = std::env::var("TERUST_TEST_DISK_SYNC").as_deref() == Ok("1");
    let dir = tempfile::tempdir()?;
    let open = |name: &str| {
        if disk {
            Vault::open(&dir.path().join(name))
        } else {
            Vault::open(Path::new(":memory:"))
        }
    };
    let a = open("owner.db")?;
    let b = open("guest.db")?;
    demo(&a)?;
    let mut owner = Engine::default();
    let recovery = owner
        .run(
            &a,
            Action::Prepare {
                invitation: url.clone(),
                credentials: true,
            },
        )?
        .copy
        .unwrap();
    owner.run(&a, Action::Confirm)?;
    let synced = owner.status(&a)?;
    assert_eq!(synced.hosts, 1);
    assert_eq!(synced.records, a.snapshot(true)?.len());
    assert_eq!((synced.pending, synced.version), (0, 1));
    assert!(synced.last > 0);
    assert_eq!(a.local_revision(), Some(synced.local_revision));
    let mut duplicate = Engine::default();
    duplicate.run(
        &b,
        Action::Prepare {
            invitation: url,
            credentials: false,
        },
    )?;
    assert!(duplicate.run(&b, Action::Confirm).is_err());
    assert!(!duplicate.status(&b)?.connected);
    let mut guest = Engine::default();
    let request = guest.run(&b, Action::Request)?.copy.unwrap().to_string();
    let ticket = owner.run(&a, Action::Authorize(request))?.copy.unwrap();
    guest.run(&b, Action::Join(ticket.to_string()))?;
    assert!(b.hosts()?.is_empty());
    guest.run(&b, Action::Confirm)?;
    assert!(a.snapshot(true)? == b.snapshot(true)?);
    let b = if disk {
        drop(b);
        let reopened = open("guest.db")?;
        assert!(Engine::default().status(&reopened)?.connected);
        assert!(a.snapshot(true)? == reopened.snapshot(true)?);
        reopened
    } else {
        b
    };
    let mut guest = Engine::default();
    let ha = a.hosts()?.pop().unwrap();
    let hb = b.hosts()?.pop().unwrap();
    let mut edit = ha.profile.clone();
    edit.label = "Owner edit".into();
    a.save_host_edit(Some(ha.id), &edit, true, None, None, None)?;
    let pending = owner.status(&a)?;
    assert_eq!(pending.pending, 1);
    assert_ne!(pending.local_revision, synced.local_revision);
    b.save_host_edit(
        Some(hb.id),
        &hb.profile,
        true,
        None,
        None,
        Some(&["guest".into()]),
    )?;
    owner.run(&a, Action::Auto)?;
    assert_eq!(owner.status(&a)?.pending, 0);
    guest.run(&b, Action::Pause(true))?;
    guest.run(&b, Action::Auto)?;
    assert!(guest.status(&b)?.paused);
    assert!(guest.status(&b)?.pending > 0);
    assert_eq!(b.hosts()?[0].profile.label, "QA-device");
    guest.run(&b, Action::Pause(false))?;
    guest.run(&b, Action::Auto)?;
    owner.run(&a, Action::Auto)?;
    assert_eq!(a.host_tags()?[&ha.id], ["guest"]);
    assert_eq!(b.hosts()?[0].profile.label, "Owner edit");
    let package = a.save_snippet_package(None, "QA-package")?;
    let item = &a.snippets()?[0];
    a.save_snippet_details(
        Some(item.id),
        &item.label,
        &item.script,
        Some(package),
        &[ha.id],
    )?;
    owner.run(&a, Action::Auto)?;
    guest.run(&b, Action::Auto)?;
    let received = &b.snippets()?[0];
    assert_eq!(received.package, Some(b.snippet_packages()?[0].id));
    assert_eq!(received.targets, [hb.id]);
    a.save_snippet(Some(a.snippets()?[0].id), "left", "echo QA-local")?;
    b.save_snippet(Some(b.snippets()?[0].id), "right", "echo QA-right")?;
    owner.run(&a, Action::Auto)?;
    assert!(guest.run(&b, Action::Auto).is_err());
    assert!(guest.status(&b)?.pending > 0);
    guest.run(&b, Action::Sync(Choice::Remote))?;
    assert_eq!(guest.status(&b)?.pending, 0);
    assert_eq!(b.snippets()?[0].label, "left");
    a.save_snippet(None, "fresh remote", "echo incoming")?;
    owner.run(&a, Action::Auto)?;
    let excess = b.import_private_key("over limit", &"x".repeat(1_200_000))?;
    let failed = guest.run(&b, Action::Auto).err().unwrap();
    assert!(failed.to_string().contains("snapshot limit"));
    assert!(guest.applied_changes());
    assert!(b.snippets()?.iter().any(|s| s.label == "fresh remote"));
    b.remove_private_key(excess)?;
    guest.run(&b, Action::Auto)?;
    assert!(!guest.applied_changes());
    // The owner removes a host while the peer creates a new linked snippet.
    let extra = a.duplicate_host(ha.id)?;
    owner.run(&a, Action::Auto)?;
    guest.run(&b, Action::Auto)?;
    let peer_host = b.hosts()?.into_iter().find(|h| h.id != hb.id).unwrap();
    a.remove_host(extra)?;
    b.save_snippet_details(None, "linked", "echo linked", None, &[peer_host.id])?;
    guest.run(&b, Action::Auto)?;
    let conflict = owner.run(&a, Action::Auto).err().unwrap();
    assert!(conflict.is::<terust_sync::Conflict>());
    assert!(!owner.applied_changes());
    owner.run(&a, Action::Sync(Choice::Local))?;
    assert!(owner.applied_changes());
    guest.run(&b, Action::Auto)?;
    assert!(a.snapshot(true)? == b.snapshot(true)?);
    assert_eq!(b.hosts()?.len(), 1);
    let kept = a
        .snippets()?
        .into_iter()
        .find(|s| s.label == "linked")
        .unwrap();
    assert!(kept.targets.is_empty());
    a.remove_snippets(&[kept.id], &[])?;
    owner.run(&a, Action::Auto)?;
    guest.run(&b, Action::Auto)?;
    // A device that must be revoked can have conflicting unpublished edits
    // on the owner. Neither the conflict nor an oversized local Vault should
    // delay revocation or publish the owner's edits.
    let a_id = a.snippets()?[0].id;
    a.save_snippet(Some(a_id), "local", "echo local")?;
    b.save_snippet(Some(b.snippets()?[0].id), "remote", "echo remote")?;
    guest.run(&b, Action::Auto)?;
    let huge = a.import_private_key("oversized fixture", &"x".repeat(1_200_000))?;
    assert!(owner.run(&a, Action::Auto).is_err());
    let guest_id = guest.status(&b)?.id;
    owner.run(&a, Action::Revoke(guest_id.clone()))?;
    assert!(!owner.status(&a)?.devices.contains(&guest_id));
    assert_eq!(a.snippets()?[0].label, "local");
    a.remove_private_key(huge)?;
    let mut owner = Engine::default();
    let conflict = owner.run(&a, Action::Auto).err().unwrap();
    assert!(conflict.to_string().contains("conflicting records"));
    owner.run(&a, Action::Sync(Choice::Remote))?;
    assert_eq!(a.snippets()?[0].label, "remote");
    assert!(a.snapshot(true)? == b.snapshot(true)?);
    let before_error = guest.status(&b)?.last;
    assert!(guest.run(&b, Action::Auto).is_err());
    assert_eq!(guest.status(&b)?.last, before_error);
    let c = Vault::open(Path::new(":memory:"))?;
    let mut fresh = Engine::default();
    assert!(
        fresh
            .run(&c, Action::Recover(format!("{}wrong", recovery.as_str())))
            .is_err()
    );
    fresh.run(&c, Action::Recover(recovery.to_string()))?;
    fresh.run(&c, Action::Confirm)?;
    assert!(owner.run(&a, Action::Auto).is_err());
    assert!(a.snapshot(true)? == c.snapshot(true)?);
    let host = c.hosts()?[0].id;
    c.remove_host(host)?;
    assert!(fresh.status(&c)?.pending > 0);
    fresh.run(&c, Action::Auto)?;
    assert_eq!(fresh.status(&c)?.hosts, 0);
    assert_eq!(fresh.status(&c)?.pending, 0);
    let mut old = c.snapshot(true)?;
    // Disconnect discards pending remote trust suggestions only. Nothing
    // imported by sync should have been promoted into local SSH trust.
    assert!(c.known_hosts()?.is_empty());
    assert!(old.remove("pin:localhost:22").is_some());
    fresh.run(&c, Action::Disconnect)?;
    assert!(c.sync_state()?.is_none());
    assert!(old == c.snapshot(true)?);
    Ok(())
}
