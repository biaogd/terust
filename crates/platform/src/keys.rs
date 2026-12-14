//! A vault stores one opaque reference. Only this module interprets it.
use anyhow::{Result, ensure};
use zeroize::Zeroizing;

const SERVICE: &str = "dev.terust.vault-encryption";

#[cfg(target_os = "linux")]
#[path = "keys/linux.rs"]
mod backend;
#[cfg(windows)]
#[path = "keys/windows.rs"]
mod backend;

#[cfg(target_os = "macos")]
mod backend {
    use super::*;
    use anyhow::Context;
    use security_framework::passwords::{get_generic_password, set_generic_password};

    pub(super) fn store(account: &str, key: &[u8; 32]) -> Result<String> {
        set_generic_password(SERVICE, account, key)
            .context("Cannot save vault encryption key in macOS Keychain")?;
        Ok(account.to_owned())
    }

    pub(super) fn load(account: &str) -> Result<Zeroizing<Vec<u8>>> {
        get_generic_password(SERVICE, account)
            .map(Zeroizing::new)
            .context("Cannot unlock host passwords in macOS Keychain")
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
mod backend {
    use super::*;
    pub(super) fn store(_: &str, _: &[u8; 32]) -> Result<String> {
        anyhow::bail!("No system key store for this platform")
    }
    pub(super) fn load(_: &str) -> Result<Zeroizing<Vec<u8>>> {
        anyhow::bail!("No system key store for this platform")
    }
}

fn check_account(account: &str) -> Result<()> {
    ensure!(
        account.len() == 32 && account.bytes().all(|b| b.is_ascii_hexdigit()),
        "Invalid vault key account"
    );
    Ok(())
}

pub fn store(account: &str, key: &[u8; 32]) -> Result<String> {
    check_account(account)?;
    backend::store(account, key)
}

pub fn load(reference: &str) -> Result<Zeroizing<Vec<u8>>> {
    #[cfg(not(windows))]
    check_account(reference)?;
    let key = backend::load(reference)?;
    ensure!(key.len() == 32, "Invalid vault encryption key");
    Ok(key)
}
