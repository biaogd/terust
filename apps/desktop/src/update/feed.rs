//! Only signed, version-bound names may become local paths or installer URLs.
use anyhow::{Context, Result, ensure};
use reqwest::blocking::Client;
use ring::{digest, signature};
use semver::Version;
use serde::Deserialize;
use std::{
    fs::File,
    io::{Read, Write},
    path::PathBuf,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    time::Duration,
};

const API: &str = "https://api.github.com/repos/biaogd/terust/releases/latest";
pub(super) const RELEASES: &str = "https://github.com/biaogd/terust/releases";
const KEY: &str = include_str!("../../../../scripts/update-public.hex");
const LIMIT: u64 = 256 * 1024 * 1024;

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
}

#[derive(Deserialize)]
struct Manifest {
    app: String,
    version: String,
    packages: Vec<Package>,
    notes: String,
}

#[derive(Clone, Deserialize)]
pub(super) struct Package {
    pub name: String,
    pub size: u64,
    sha256: String,
}

#[derive(Clone)]
pub(super) struct Update {
    pub version: Version,
    pub package: Option<Package>,
    pub notes: String,
}

#[derive(Default)]
pub(super) struct Progress {
    pub received: AtomicU64,
    pub cancelled: AtomicBool,
}

pub(super) struct Download {
    pub dir: tempfile::TempDir,
    pub path: PathBuf,
}

fn client(seconds: u64) -> Result<Client> {
    Ok(Client::builder()
        .https_only(true)
        .user_agent("Terust")
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(seconds))
        .build()?)
}

fn get(client: &Client, url: &str, limit: u64) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    client
        .get(url)
        .send()?
        .error_for_status()?
        .take(limit + 1)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= limit, "Update response too large");
    Ok(bytes)
}

fn asset_url(version: &Version, name: &str) -> String {
    format!("{RELEASES}/download/v{version}/{name}")
}

fn stable(release: &Release) -> Result<Version> {
    let tag = &release.tag_name;
    let version = Version::parse(tag.strip_prefix('v').unwrap_or(tag))?;
    ensure!(
        !release.draft && !release.prerelease && version.pre.is_empty() && version.build.is_empty(),
        "Expected a stable release"
    );
    Ok(version)
}

pub(super) fn check(current: &Version) -> Result<Option<Update>> {
    let custom = std::env::var("TERUST_UPDATE_URL")
        .ok()
        .or_else(|| option_env!("TERUST_UPDATE_URL").map(String::from));
    let client = client(15)?;
    let release: Release =
        serde_json::from_slice(&get(&client, custom.as_deref().unwrap_or(API), 256 * 1024)?)?;
    let version = stable(&release)?;
    if version <= *current {
        return Ok(None);
    }
    let has = |name: &str| release.assets.iter().any(|a| a.name == name);
    if custom.is_some() || !has("update.json") || !has("update.sig") {
        return Ok(Some(Update {
            version,
            package: None,
            notes: "No signed update manifest is available. In-app installation is disabled."
                .into(),
        }));
    }
    let bytes = get(&client, &asset_url(&version, "update.json"), 128 * 1024)?;
    let sig = get(&client, &asset_url(&version, "update.sig"), 64)?;
    let update = verify_manifest(&version, &bytes, &sig, &hex(KEY.trim())?)?;
    if let Some(pkg) = &update.package {
        ensure!(
            release
                .assets
                .iter()
                .any(|a| a.name == pkg.name && a.size == pkg.size),
            "Installer missing or size differs from signed manifest"
        );
    }
    Ok(Some(update))
}

fn hex(s: &str) -> Result<[u8; 32]> {
    ensure!(s.is_ascii() && s.len() == 64, "Invalid key or digest");
    let mut bytes = [0; 32];
    for (i, b) in bytes.iter_mut().enumerate() {
        *b = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16)?;
    }
    Ok(bytes)
}

fn matches_platform(name: &str, version: &Version, os: &str, arch: &str) -> bool {
    let Some(suffix) = name.strip_prefix(&format!("Terust-{version}-")) else {
        return false;
    };
    matches!(
        (os, arch, suffix),
        (
            "macos",
            "aarch64",
            "macOS-arm64.dmg" | "macOS-arm64-adhoc.dmg"
        ) | ("windows", "x86_64", "Windows-x64-Setup.exe")
            | ("linux", "x86_64", "Linux-amd64.deb")
    )
}

fn verify_manifest(version: &Version, bytes: &[u8], sig: &[u8], key: &[u8]) -> Result<Update> {
    signature::UnparsedPublicKey::new(&signature::ED25519, key)
        .verify(bytes, sig)
        .map_err(|_| anyhow::anyhow!("Invalid update signature"))?;
    let manifest: Manifest = serde_json::from_slice(bytes)?;
    ensure!(
        manifest.app == "dev.terust.desktop" && manifest.version == version.to_string(),
        "Signed release mismatch"
    );
    let mut packages = manifest.packages.into_iter().filter(|pkg| {
        matches_platform(
            &pkg.name,
            version,
            std::env::consts::OS,
            std::env::consts::ARCH,
        )
    });
    let package = packages.next();
    ensure!(packages.next().is_none(), "Ambiguous installer");
    if let Some(pkg) = &package {
        ensure!((1..=LIMIT).contains(&pkg.size), "Invalid installer size");
        hex(&pkg.sha256)?;
    }
    let notes = if package.is_none() {
        format!(
            "There is no installer for this platform.\n\n{}",
            manifest.notes
        )
    } else {
        manifest.notes
    };
    Ok(Update {
        version: version.clone(),
        package,
        notes,
    })
}

fn checked_copy(
    mut input: impl Read,
    mut output: impl Write,
    pkg: &Package,
    progress: &Progress,
) -> Result<()> {
    let mut digest = digest::Context::new(&digest::SHA256);
    let mut total = 0;
    let mut buf = [0; 64 * 1024];
    loop {
        ensure!(
            !progress.cancelled.load(Ordering::Relaxed),
            "Download cancelled"
        );
        let n = input.read(&mut buf)?;
        if n == 0 {
            break;
        }
        total += n as u64;
        ensure!(total <= pkg.size, "Installer too large");
        digest.update(&buf[..n]);
        output.write_all(&buf[..n])?;
        progress.received.store(total, Ordering::Relaxed);
    }
    ensure!(
        total == pkg.size && digest.finish().as_ref() == hex(&pkg.sha256)?,
        "Installer verification failed"
    );
    Ok(())
}

pub(super) fn download(update: &Update, progress: &Progress) -> Result<Download> {
    let pkg = update.package.as_ref().context("No matching installer")?;
    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(std::fs::Permissions::from_mode(0o700));
    }
    let dir = builder.prefix("terust-update-").tempdir()?;
    let path = dir.path().join(&pkg.name);
    let file = File::create_new(&path)?;
    let response = client(300)?
        .get(asset_url(&update.version, &pkg.name))
        .send()?
        .error_for_status()?;
    checked_copy(response, &file, pkg, progress)?;
    file.sync_all()?;
    Ok(Download { dir, path })
}

impl Download {
    pub fn verify(&self, pkg: &Package) -> Result<()> {
        ensure!(
            self.path == self.dir.path().join(&pkg.name) && self.path.symlink_metadata()?.is_file(),
            "Unexpected installer path"
        );
        checked_copy(
            File::open(&self.path)?,
            std::io::sink(),
            pkg,
            &Progress::default(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::{
        rand::SystemRandom,
        signature::{Ed25519KeyPair, KeyPair},
    };
    use serde_json::json;

    #[test]
    fn only_valid_release_tags_are_used_for_updates() {
        let parse = |s: &str| stable(&serde_json::from_str::<Release>(s)?);
        assert_eq!(
            parse(r#"{"tag_name":"v1.2.0"}"#).unwrap(),
            Version::new(1, 2, 0)
        );
        for invalid in [
            r#"{"tag_name":"latest"}"#,
            r#"{"message":"unavailable"}"#,
            "",
            r#"{"tag_name":"v1.0.1","draft":true}"#,
            r#"{"tag_name":"v1.0.1","prerelease":true}"#,
            r#"{"tag_name":"v1.0.1-rc.4"}"#,
            r#"{"tag_name":"v1.0.1+build"}"#,
        ] {
            assert!(parse(invalid).is_err());
        }
    }

    #[test]
    fn exact_platform_only() {
        let v = Version::new(1, 2, 3);
        // The portable archive is signed for manual downloads. Only the DEB
        // can be handed off to the Linux package installer.
        assert!(!matches_platform(
            "Terust-1.2.3-Linux-amd64.tar.gz",
            &v,
            "linux",
            "x86_64"
        ));
        for (os, arch, name) in [
            ("macos", "aarch64", "macOS-arm64-adhoc.dmg"),
            ("macos", "aarch64", "macOS-arm64.dmg"),
            ("windows", "x86_64", "Windows-x64-Setup.exe"),
            ("linux", "x86_64", "Linux-amd64.deb"),
        ] {
            let file = format!("Terust-{v}-{name}");
            assert!(matches_platform(&file, &v, os, arch));
            assert!(!matches_platform(&file, &v, os, "other"));
            assert!(!matches_platform(&format!("../{file}"), &v, os, arch));
            assert!(!matches_platform(&file, &Version::new(1, 2, 4), os, arch));
        }
    }

    #[test]
    fn signature_binds_release_and_installer_and_supports_cancellation() {
        let v = Version::new(1, 2, 3);
        let private = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
        let pair = Ed25519KeyPair::from_pkcs8(private.as_ref()).unwrap();
        let public = pair.public_key().as_ref();
        let packages: Vec<_> = [
            "macOS-arm64-adhoc.dmg",
            "Windows-x64-Setup.exe",
            "Linux-amd64.deb",
            "Linux-amd64.tar.gz",
        ]
        .iter()
        .map(|name| {
            json!({
                "name":format!("Terust-{v}-{name}"),
                "size":3,
                "sha256":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
            })
        })
        .collect();
        let mut bytes = serde_json::to_vec(
            &json!({"app":"dev.terust.desktop","version":"1.2.3","packages":packages,"notes":"QA"}),
        )
        .unwrap();
        let sig = pair.sign(&bytes);
        let verify = |v: &Version, b: &[u8]| verify_manifest(v, b, sig.as_ref(), public);
        let update = verify(&v, &bytes).unwrap();
        assert!(verify(&Version::new(1, 2, 4), &bytes).is_err());
        assert!(verify_manifest(&v, &bytes, sig.as_ref(), &hex(KEY.trim()).unwrap()).is_err());
        bytes[0] ^= 1;
        assert!(verify(&v, &bytes).is_err());
        assert_eq!(
            update.package.is_some(),
            cfg!(any(
                all(target_os = "macos", target_arch = "aarch64"),
                all(any(windows, target_os = "linux"), target_arch = "x86_64")
            ))
        );
        let Some(package) = update.package else {
            return;
        };
        let progress = Progress::default();
        let mut out = vec![];
        checked_copy(b"abc".as_slice(), &mut out, &package, &progress).unwrap();
        assert_eq!(out, b"abc");
        for invalid in ["", "ab", "xyz", "abcd"] {
            assert!(
                checked_copy(invalid.as_bytes(), std::io::sink(), &package, &progress).is_err()
            );
        }
        progress.cancelled.store(true, Ordering::Relaxed);
        assert!(checked_copy(b"abc".as_slice(), std::io::sink(), &package, &progress).is_err());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(&package.name);
        let file = Download { dir, path };
        std::fs::write(&file.path, b"abc").unwrap();
        file.verify(&package).unwrap();
        std::fs::write(&file.path, b"bad").unwrap();
        assert!(file.verify(&package).is_err());
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires network access to the public release feed"]
fn public_feed_probes_both_sides_of_latest() -> Result<()> {
    let latest = check(&Version::new(0, 0, 0))?.context("No published release")?;
    assert!(check(&latest.version)?.is_none());
    Ok(())
}

#[cfg(test)]
#[test]
#[ignore = "requires GitHub and a locally signed copy of the v0.1.1 manifest"]
fn download_historical_installer_with_test_signature() -> Result<()> {
    let dir = PathBuf::from(
        std::env::var_os("TERUST_UPDATE_SIGNED_FIXTURE").context("Missing test manifest")?,
    );
    let key = hex(std::fs::read_to_string(dir.join("test-public.hex"))?.trim())?;
    ensure!(key != hex(KEY.trim())?, "Use a disposable test key");
    let version = Version::new(0, 1, 1);
    let update = verify_manifest(
        &version,
        &std::fs::read(dir.join("update.json"))?,
        &std::fs::read(dir.join("update.sig"))?,
        &key,
    )?;
    let progress = Progress::default();
    let downloaded = download(&update, &progress)?;
    let package = update.package.as_ref().context("No installer")?;
    assert_eq!(progress.received.load(Ordering::Relaxed), package.size);
    downloaded.verify(package)?;
    Ok(())
}
