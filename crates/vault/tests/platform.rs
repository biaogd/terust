use anyhow::Result;
use terust_platform::desktop_lock;

#[cfg(target_os = "linux")]
#[test]
fn no_secret_service_leaves_vault_unpaired() -> Result<()> {
    use std::{env, process::Command};
    if env::var_os("TERUST_TEST_NO_BUS").is_none() {
        let status = Command::new(env::current_exe()?)
            .args(["--exact", "no_secret_service_leaves_vault_unpaired"])
            .env("TERUST_TEST_NO_BUS", "1")
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/dev/null")
            .status()?;
        assert!(status.success());
        return Ok(());
    }
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("vault.sqlite3");
    let vault = terust_vault::Vault::open(&path)?;
    assert!(vault.check_sync_storage().is_err());
    assert!(vault.save_sync_state(Some("do-not-persist")).is_err());
    assert!(vault.enable_mcp(true).is_err());
    assert!(!vault.mcp_enabled()?);
    assert!(vault.sync_state()?.is_none());
    let db = rusqlite::Connection::open(&path)?;
    let count: i64 = db.query_row("SELECT count(*) FROM vault_key", [], |r| r.get(0))?;
    assert_eq!(count, 0);
    Ok(())
}

#[test]
fn one_desktop_per_vault_but_mcp_can_open_it() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("vault.sqlite3");
    let guard = desktop_lock(&path)?;
    let first = terust_vault::Vault::open(&path)?;
    let db = rusqlite::Connection::open(&path)?;
    db.execute(
        "INSERT INTO session_logs(kind,event) VALUES('SSH','Connected')",
        [],
    )?;
    assert!(desktop_lock(&path).is_err());
    let other = terust_vault::Vault::open(&path)?;
    assert_eq!(first.hosts()?, other.hosts()?);
    assert!(first.session_logs()?[0].ended.is_none());
    drop(guard);
    let _next = desktop_lock(&path)?;
    other.interrupt_open_logs()?;
    assert_eq!(first.session_logs()?[0].event, "Interrupted");
    Ok(())
}
