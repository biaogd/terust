use anyhow::{Context, Result};
use std::{fs, os::unix::fs::DirBuilderExt, path::PathBuf};

// Keep the descriptor alive for the entire desktop session. A process crash
// releases the OS lock, so a stale file cannot prevent the next launch.
pub(crate) fn desktop_lock(path: &std::path::Path) -> Result<fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    let file = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path.with_extension("desktop.lock"))?;
    file.try_lock()
        .context("Another Terust desktop is already using this Vault")?;
    Ok(file)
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
pub(crate) fn vault_path() -> Result<PathBuf> {
    let dir = match std::env::var_os("TERUST_DATA_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => std::env::home_dir()
            .context("Home directory unavailable")?
            .join("Library/Application Support/Terust"),
    };
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)?;
    Ok(dir.join("vault.sqlite3"))
}
