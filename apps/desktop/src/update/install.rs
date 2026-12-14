//! Keep staging work off the UI thread. Only the final, explicitly confirmed
//! handoff may replace the application or launch the platform installer.
use super::feed::{Download, Update};
use anyhow::{Context, Result, ensure};
#[cfg(not(windows))]
use std::path::Path;
use std::process::Command;

pub(super) struct Prepared {
    #[cfg(target_os = "macos")]
    stage: tempfile::TempDir,
}

pub(super) fn prepare(file: &Download, update: &Update) -> Result<Prepared> {
    let version = semver::Version::parse(env!("CARGO_PKG_VERSION"))?;
    ensure!(update.version > version, "Refusing downgrade or reinstall");
    file.verify(update.package.as_ref().context("Missing installer")?)?;
    #[cfg(target_os = "macos")]
    {
        let target = Path::new("/Applications/Terust.app");
        ensure!(
            std::env::current_exe()? == target.join("Contents/MacOS/Terust")
                && target.symlink_metadata()?.is_dir(),
            "Install Terust in Applications first"
        );
        stage_image(&file.path, target, &update.version.to_string())
    }
    #[cfg(not(target_os = "macos"))]
    {
        #[cfg(target_os = "linux")]
        {
            let mime = Command::new("/usr/bin/xdg-mime")
                .args(["query", "filetype"])
                .arg(&file.path)
                .output()?;
            let mime_type = std::str::from_utf8(&mime.stdout)?.trim();
            ensure!(
                mime.status.success()
                    && matches!(
                        mime_type,
                        "application/vnd.debian.binary-package" | "application/x-deb"
                    ),
                "Your desktop did not recognize this DEB. Use the manual apt instructions in Releases."
            );
            let handler = Command::new("/usr/bin/xdg-mime")
                .args(["query", "default", mime_type])
                .output()?;
            ensure!(
                handler.status.success() && !handler.stdout.trim_ascii().is_empty(),
                "No DEB installer is configured. Download the package from Releases and use apt."
            );
        }
        Ok(Prepared {})
    }
}

#[cfg(target_os = "macos")]
fn run(cmd: &mut Command) -> Result<()> {
    ensure!(
        cmd.status()?.success(),
        "Failed to run {}",
        cmd.get_program().to_string_lossy()
    );
    Ok(())
}

#[cfg(target_os = "macos")]
fn stage_image(image: &Path, target: &Path, version: &str) -> Result<Prepared> {
    use std::os::unix::fs::PermissionsExt;
    let stage = tempfile::Builder::new()
        .prefix(".terust-update-")
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir_in(target.parent().context("No application directory")?)?;
    let mount = tempfile::tempdir()?;
    run(Command::new("/usr/bin/hdiutil")
        .args([
            "attach",
            "-quiet",
            "-readonly",
            "-nobrowse",
            "-noautoopen",
            "-mountpoint",
        ])
        .arg(mount.path())
        .arg(image))?;
    let source = mount.path().join("Terust.app");
    let app = stage.path().join("Terust.app");
    let copied = run(Command::new("/usr/bin/ditto").arg(&source).arg(&app));
    let detached = run(Command::new("/usr/bin/hdiutil")
        .args(["detach", "-quiet"])
        .arg(mount.path()));
    if detached.is_err() {
        // Never recursively clean a mount point which is still in use.
        let _ = mount.keep();
    }
    detached?;
    copied?;
    ensure!(
        app.symlink_metadata()?.is_dir()
            && app
                .join("Contents/MacOS/Terust")
                .symlink_metadata()?
                .is_file(),
        "Invalid app bundle"
    );
    run(Command::new("/usr/bin/codesign")
        .args(["--verify", "--strict", "--deep"])
        .arg(&app))?;
    for (name, expected) in [
        ("CFBundleIdentifier", "dev.terust.desktop"),
        ("CFBundleExecutable", "Terust"),
        ("TerustVersion", version),
    ] {
        let value = Command::new("/usr/bin/plutil")
            .args(["-extract", name, "raw", "-o", "-"])
            .arg(app.join("Contents/Info.plist"))
            .output()?;
        ensure!(
            value.status.success() && String::from_utf8(value.stdout)?.trim() == expected,
            "Unexpected bundle metadata"
        );
    }
    Ok(Prepared { stage })
}

#[cfg(target_os = "macos")]
fn swap(old: &Path, new: &Path) -> Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let a = CString::new(old.as_os_str().as_bytes())?;
    let b = CString::new(new.as_os_str().as_bytes())?;
    // SAFETY: both paths are live, NUL-terminated strings for this syscall.
    if unsafe { libc::renamex_np(a.as_ptr(), b.as_ptr(), libc::RENAME_SWAP) } != 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(())
}

impl Prepared {
    #[cfg(target_os = "macos")]
    pub fn launch(self, _file: Download) -> Result<()> {
        use std::os::unix::process::CommandExt;
        let target = Path::new("/Applications/Terust.app");
        let staged = self.stage.path().join("Terust.app");
        swap(target, &staged)?;
        // Keep the previous bundle on the same volume for recovery. Pass
        // paths as arguments, never interpolate release data into shell code.
        let backup = self.stage.keep();
        let result = Command::new("/bin/sh")
            .args([
                "-c",
                r#"
            while kill -0 "$1" 2>/dev/null; do /bin/sleep 0.2; done
            /usr/bin/open -n "$2" || /usr/bin/open -n "$3"
        "#,
                "terust-restart",
            ])
            .arg(std::process::id().to_string())
            .arg(target)
            .arg(&staged)
            .process_group(0)
            .spawn();
        if let Err(error) = result {
            swap(target, &staged)
                .with_context(|| format!("Previous app saved in {}", backup.display()))?;
            return Err(error.into());
        }
        Ok(())
    }

    #[cfg(windows)]
    pub fn launch(self, file: Download) -> Result<()> {
        Command::new(&file.path)
            .args(["/UPDATE=1", "/NORESTART"])
            .spawn()?;
        let _ = file.dir.keep();
        Ok(())
    }

    #[cfg(target_os = "linux")]
    pub fn launch(self, file: Download) -> Result<()> {
        // The system package handler owns authentication and installation.
        let opener = Path::new("/usr/bin/xdg-open");
        Command::new(opener).arg(&file.path).spawn()?;
        let _ = file.dir.keep();
        Ok(())
    }
}

#[cfg(all(test, target_os = "macos"))]
#[test]
fn atomic_swap_and_restore_in_isolation() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("Terust.app");
    let replacement = dir.path().join("next.app");
    std::fs::create_dir(&target).unwrap();
    std::fs::write(target.join("old"), b"v1").unwrap();
    assert!(swap(&target, &replacement).is_err());
    assert!(target.join("old").exists());
    std::fs::create_dir(&replacement).unwrap();
    std::fs::write(replacement.join("new"), b"v2").unwrap();
    swap(&target, &replacement).unwrap();
    assert!(target.join("new").exists() && replacement.join("old").exists());
    swap(&target, &replacement).unwrap();
    assert!(target.join("old").exists() && replacement.join("new").exists());
}

#[cfg(all(test, target_os = "macos"))]
#[test]
#[ignore = "requires two archived release DMGs in TERUST_UPDATE_FIXTURES"]
fn upgrade_and_roll_back_archived_bundles() -> Result<()> {
    let fixtures =
        std::env::var_os("TERUST_UPDATE_FIXTURES").context("Missing archive directory")?;
    let scratch = tempfile::tempdir()?;
    let target = scratch.path().join("Terust.app");
    let archive = |version: &str| {
        Path::new(&fixtures).join(format!("v{version}/Terust-{version}-macOS-arm64-adhoc.dmg"))
    };
    let exe = |app: &Path| app.join("Contents/MacOS/Terust");
    let old = stage_image(&archive("0.1.0"), &target, "0.1.0")?;
    std::fs::rename(old.stage.path().join("Terust.app"), &target)?;
    let original = std::fs::read(exe(&target))?;
    assert!(stage_image(&archive("0.1.1"), &target, "9.9.9").is_err());
    let new = stage_image(&archive("0.1.1"), &target, "0.1.1")?;
    let staged = new.stage.path().join("Terust.app");
    swap(&target, &staged)?;
    assert_ne!(std::fs::read(exe(&target))?, original);
    run(Command::new("/usr/bin/codesign")
        .args(["--verify", "--strict"])
        .arg(&target))?;
    swap(&target, &staged)?;
    assert_eq!(std::fs::read(exe(&target))?, original);
    Ok(())
}
