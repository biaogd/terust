use anyhow::Result;
use std::{env, path::PathBuf, process::Command};
use terust_platform::{setup_path, vault_path};

// Use subprocesses so parallel tests never change each other's environment.
#[test]
fn platform_directories() -> Result<()> {
    if let Some(root) = env::var_os("TERUST_TEST_PATH_ROOT") {
        let root = PathBuf::from(root);
        let (data, invite) = if env::var_os("TERUST_DATA_DIR").is_some() {
            (root.join("自定义 vault"), None)
        } else if cfg!(target_os = "macos") {
            let base = root.join("Library/Application Support");
            (
                base.join("Terust"),
                Some(base.join("Terust Sync/Setup.txt")),
            )
        } else {
            let data = if cfg!(windows) {
                root.join("local/Terust")
            } else if env::var_os("XDG_DATA_HOME").is_some() {
                root.join("xdg/terust")
            } else {
                root.join(".local/share/terust")
            };
            let invite = data.join("sync/Setup.txt");
            (data, Some(invite))
        };
        assert_eq!(vault_path()?, data.join("vault.sqlite3"));
        assert_eq!(setup_path(), invite);
        assert!(data.is_dir());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(data.metadata()?.permissions().mode() & 0o077, 0);
        }
        return Ok(());
    }
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    for case in ["default", "xdg", "custom"] {
        let mut child = Command::new(env::current_exe()?);
        child
            .args(["--exact", "platform_directories"])
            .env("TERUST_TEST_PATH_ROOT", root)
            .env("HOME", root)
            .env("LOCALAPPDATA", root.join("local"))
            .env_remove("XDG_DATA_HOME")
            .env_remove("TERUST_DATA_DIR");
        if case == "xdg" {
            child.env("XDG_DATA_HOME", root.join("xdg"));
        } else if case == "custom" {
            child.env("TERUST_DATA_DIR", root.join("自定义 vault"));
        }
        assert!(child.status()?.success(), "path case {case}");
    }
    Ok(())
}
