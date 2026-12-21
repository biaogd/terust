use anyhow::{Result, ensure};
use std::fs::File;
use std::path::{Component, Path};

/// Called only after approval. Never follow a link substituted for a component
/// of the displayed path, and never pass a device or pipe to the transfer.
pub fn open_upload_source(path: &Path) -> Result<File> {
    ensure!(
        path.is_absolute() && !path.components().any(|c| c == Component::ParentDir),
        "Invalid local path"
    );
    let file = open(path)?;
    ensure!(file.metadata()?.is_file(), "Not a regular file");
    Ok(file)
}

#[cfg(unix)]
fn open(path: &Path) -> Result<File> {
    use rustix::fs::{Mode, OFlags, openat};
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK;
    let mut dir = rustix::fs::open("/", flags | OFlags::DIRECTORY, Mode::empty())?;
    let mut parts = path.components().skip(1).peekable();
    // macOS exposes /tmp and /var as system aliases under /private.
    #[cfg(target_os = "macos")]
    if path.starts_with("/tmp") || path.starts_with("/var") {
        dir = openat(&dir, "private", flags | OFlags::DIRECTORY, Mode::empty())?;
    }
    while let Some(part) = parts.next() {
        let Component::Normal(name) = part else {
            anyhow::bail!("Invalid path component")
        };
        if parts.peek().is_none() {
            return Ok(openat(&dir, name, flags | OFlags::NOCTTY, Mode::empty())?.into());
        }
        dir = openat(&dir, name, flags | OFlags::DIRECTORY, Mode::empty())?;
    }
    anyhow::bail!("Missing filename")
}

#[cfg(windows)]
fn open(path: &Path) -> Result<File> {
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use std::path::{PathBuf, Prefix};
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_SHARE_READ, FILE_SHARE_WRITE,
    };
    let mut parts = path.components();
    ensure!(
        matches!(parts.next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_))),
        "Expected a drive path"
    );
    let mut current = PathBuf::from(path.components().next().unwrap().as_os_str());
    current.push(r"\");
    let mut parts = parts.skip(1).peekable();
    // Keep each parent open without FILE_SHARE_DELETE until the file is open.
    let mut parents = Vec::new();
    while let Some(part) = parts.next() {
        let Component::Normal(name) = part else {
            anyhow::bail!("Invalid path component")
        };
        let text = name.to_string_lossy();
        ensure!(
            !text.contains(':') && !text.ends_with([' ', '.']),
            "Invalid filename"
        );
        current.push(name);
        let file = File::options()
            .read(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
            .open(&current)?;
        let meta = file.metadata()?;
        ensure!(
            meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0,
            "Unexpected link"
        );
        if parts.peek().is_none() {
            return Ok(file);
        }
        ensure!(meta.is_dir(), "Expected a directory");
        parents.push(file);
    }
    anyhow::bail!("Missing filename")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upload_requires_an_absolute_regular_file() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let file = root.join("sample.bin");
        std::fs::write(&file, b"sample")?;
        assert_eq!(open_upload_source(&file)?.metadata()?.len(), 6);
        assert!(open_upload_source(root).is_err());
        assert!(open_upload_source(Path::new("sample.bin")).is_err());
        assert!(open_upload_source(&root.join("missing/../sample.bin")).is_err());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&file, root.join("linked"))?;
            std::os::unix::fs::symlink(root, root.join("alias"))?;
            assert!(open_upload_source(&root.join("linked")).is_err());
            assert!(open_upload_source(&root.join("alias/sample.bin")).is_err());
            assert!(open_upload_source(Path::new("/dev/null")).is_err());
        }
        Ok(())
    }
}
