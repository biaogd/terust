use super::*;
use std::path::Path;

fn fixture(scope: &str) -> LogInfo {
    LogInfo {
        scope: scope.into(),
        account: "demo-user".into(),
        host: "demo-host".into(),
        ..Default::default()
    }
}

#[test]
#[cfg_attr(
    target_os = "linux",
    ignore = "requires an isolated, unlocked Secret Service"
)]
fn encrypted_logs_reopen_with_the_same_device_key() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("logs.db");
    let vault = Vault::open(&path)?;
    vault.check_sync_storage()?;
    vault.save_sync_state(Some("fixture-sync-state"))?;
    let private_key = vault.import_private_key("fixture", "fixture-key-material")?;
    vault.enable_mcp(true)?;
    let client = vault.add_mcp_client("fixture")?;
    let token = vault.mcp_token(&client)?;
    let id = vault.begin_session_log("SSH", &fixture("demo"))?;
    let account: String = vault
        .db()?
        .query_row("SELECT account FROM vault_key", [], |r| r.get(0))?;
    vault.write_session_output(id, "上一轮测试")?;
    vault.set_log_saved(id, true)?;
    vault.set_log_comment(id, "测试备注")?;
    vault.end_session_log(id, "Closed")?;
    drop(vault);
    let disk = std::fs::read(&path)?;
    for secret in [
        "fixture-sync-state",
        "fixture-key-material",
        token.as_str(),
        "上一轮测试",
    ] {
        assert!(!disk.windows(secret.len()).any(|b| b == secret.as_bytes()));
    }
    let reopened = Vault::open(&path)?;
    assert!(reopened.mcp_token(&client)? == token);
    assert!(reopened.key_details(private_key)?.private_key.as_str() == "fixture-key-material");
    assert!(reopened.sync_state()?.unwrap().as_str() == "fixture-sync-state");
    let output = reopened.session_output(id)?;
    let logs = reopened.session_logs()?;
    let reference: String = reopened
        .db()?
        .query_row("SELECT account FROM vault_key", [], |r| r.get(0))?;
    assert!(reference == account);
    #[cfg(target_os = "macos")]
    security_framework::passwords::delete_generic_password(
        "dev.terust.vault-encryption",
        &account,
    )?;
    assert_eq!(*output.unwrap(), "上一轮测试");
    assert!(logs[0].info.saved);
    assert_eq!(logs[0].info.comment, "测试备注");
    // Losing access to a key must not create a second key or rewrite metadata.
    reopened
        .db()?
        .execute("UPDATE vault_key SET account='invalid'", [])?;
    assert!(reopened.session_output(id).is_err());
    assert!(reopened.write_session_output(id, "other").is_err());
    assert!(reopened.check_sync_storage().is_err());
    assert!(reopened.mcp_token(&client).is_err());
    let after: String = reopened
        .db()?
        .query_row("SELECT account FROM vault_key", [], |r| r.get(0))?;
    assert_eq!(after, "invalid");
    Ok(())
}

#[test]
fn metadata_and_output_are_sealed_separately_and_excluded_from_sync() -> Result<()> {
    let v = Vault::open(Path::new(":memory:"))?;
    let before = v.snapshot(true)?;
    let public = v.snapshot(false)?;
    let original_revision = v.local_revision();
    let first = v.begin_session_log("SSH", &fixture("primary"))?;
    let revision = v.local_revision();
    v.write_session_output(first, "private-output")?;
    assert_eq!(v.local_revision(), revision);
    assert!(v.set_log_comment(first, "hidden-comment").is_err());
    v.set_log_saved(first, true)?;
    v.set_log_comment(first, "hidden-comment")?;
    v.end_session_log(first, "Closed")?;
    assert_eq!(v.local_revision(), original_revision);
    assert!(v.snapshot(true)? == before);
    assert!(v.snapshot(false)? == public);
    assert_eq!(v.session_logs()?[0].info.comment, "hidden-comment");
    assert_eq!(*v.session_output(first)?.unwrap(), "private-output");
    let second = v.begin_session_log("SSH", &fixture("other"))?;
    {
        let db = v.db()?;
        let (info, body): (Vec<u8>, Vec<u8>) = db.query_row(
            "SELECT metadata,transcript FROM session_logs WHERE id=?",
            [first],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        for secret in ["demo-user", "demo-host", "hidden-comment", "private-output"] {
            for bytes in [&info, &body] {
                assert!(!bytes.windows(secret.len()).any(|w| w == secret.as_bytes()));
            }
        }
        db.execute(
            "UPDATE session_logs SET transcript=? WHERE id=?",
            params![body, second],
        )?;
        db.execute(
            "UPDATE session_logs SET transcript=? WHERE id=?",
            params![info, first],
        )?;
    }
    assert!(v.session_output(first).is_err() && v.session_output(second).is_err());
    Ok(())
}

#[test]
fn concurrent_sessions_keep_latest_and_bookmarks_and_never_revive_deleted_rows() -> Result<()> {
    let v = Vault::open(Path::new(":memory:"))?;
    let start = || v.begin_session_log("SSH", &fixture("host"));
    let pinned = start()?;
    v.set_log_saved(pinned, true)?;
    v.end_session_log(pinned, "Closed")?;
    let older = start()?;
    let newer = start()?;
    v.finish_session_log(newer, "Closed", Some("final"))?;
    v.write_session_output(newer, "stale")?;
    assert_eq!(*v.session_output(newer)?.unwrap(), "final");
    assert_eq!(v.session_logs()?.len(), 3);
    v.end_session_log(older, "Closed")?;
    assert_eq!(
        v.session_logs()?.iter().map(|l| l.id).collect::<Vec<_>>(),
        [newer, pinned]
    );
    let interrupted = start()?;
    v.interrupt_open_logs()?;
    let logs = v.session_logs()?;
    assert_eq!(logs[0].event, "Interrupted");
    assert_eq!(logs[0].id, interrupted);
    assert_eq!(logs.len(), 2);
    let pending = start()?;
    v.clear_connection_events()?;
    let next = start()?;
    v.write_session_output(pending, "old")?;
    v.end_session_log(pending, "Closed")?;
    assert!(v.set_log_saved(pending, true).is_err());
    assert!(v.session_output(next)?.is_none());
    assert_eq!(v.session_logs()?.len(), 1);
    assert!(v.session_logs()?[0].ended.is_none());
    Ok(())
}
