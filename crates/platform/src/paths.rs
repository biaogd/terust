use anyhow::{Context, Result, ensure};
use std::{
    env, fs,
    path::{Path, PathBuf},
};

#[cfg(target_os = "macos")]
fn data_root() -> Result<PathBuf> {
    Ok(env::home_dir()
        .context("Home directory unavailable")?
        .join("Library/Application Support"))
}

#[cfg(target_os = "linux")]
fn data_root() -> Result<PathBuf> {
    linux_root(
        env::var_os("XDG_DATA_HOME").map(Into::into),
        env::home_dir(),
    )
}

#[cfg(windows)]
fn data_root() -> Result<PathBuf> {
    env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .context("An absolute LOCALAPPDATA directory is required")
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
fn data_root() -> Result<PathBuf> {
    anyhow::bail!("Unsupported desktop platform")
}

#[cfg(any(target_os = "linux", test))]
fn linux_root(xdg: Option<PathBuf>, home: Option<PathBuf>) -> Result<PathBuf> {
    xdg.filter(|p| p.is_absolute())
        .or_else(|| home.map(|p| p.join(".local/share")))
        .context("Home directory unavailable")
}

fn app_dir() -> Result<PathBuf> {
    Ok(data_root()?.join(if cfg!(target_os = "linux") {
        "terust"
    } else {
        "Terust"
    }))
}

/// A custom data directory must never auto-discover a personal sync invitation.
pub fn setup_path() -> Option<PathBuf> {
    if env::var_os("TERUST_DATA_DIR").is_some() {
        return None;
    }
    #[cfg(target_os = "macos")]
    return Some(data_root().ok()?.join("Terust Sync/Setup.txt"));
    #[cfg(not(target_os = "macos"))]
    Some(app_dir().ok()?.join("sync/Setup.txt"))
}

pub fn vault_path() -> Result<PathBuf> {
    let dir = match env::var_os("TERUST_DATA_DIR") {
        Some(dir) => {
            ensure!(!dir.is_empty(), "TERUST_DATA_DIR cannot be empty");
            PathBuf::from(dir)
        }
        None => app_dir()?,
    };
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(&dir)?;
    Ok(dir.join("vault.sqlite3"))
}

/// Keep this file open for the lifetime of the desktop. CLI clients do not lock.
pub fn desktop_lock(path: &Path) -> Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.create(true).write(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600).custom_flags(libc::O_NOFOLLOW);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ, FILE_SHARE_WRITE,
        };
        options
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = options.open(path.with_extension("desktop.lock"))?;
    let meta = file.metadata()?;
    ensure!(meta.is_file(), "Invalid desktop lock file");
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        ensure!(
            meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0,
            "Invalid desktop lock file"
        );
    }
    file.try_lock()
        .context("Another Terust desktop is already using this Vault")?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_xdg_directories_are_ignored() {
        let home = env::temp_dir();
        assert_eq!(
            linux_root(Some("relative".into()), Some(home.clone())).unwrap(),
            home.join(".local/share")
        );
        assert_eq!(linux_root(Some(home.clone()), None).unwrap(), home);
        assert!(linux_root(None, None).is_err());
    }

    #[test]
    fn locks_are_per_vault_and_released_on_drop() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let vault = dir.path().join("one.sqlite3");
        let first = desktop_lock(&vault)?;
        assert!(desktop_lock(&vault).is_err());
        let _other = desktop_lock(&dir.path().join("two.sqlite3"))?;
        drop(first);
        desktop_lock(&vault)?;
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn lock_does_not_follow_symlinks() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let vault = dir.path().join("vault.sqlite3");
        fs::write(&vault, b"untouched")?;
        std::os::unix::fs::symlink(&vault, vault.with_extension("desktop.lock"))?;
        assert!(desktop_lock(&vault).is_err());
        assert_eq!(fs::read(&vault)?, b"untouched");
        Ok(())
    }
}
