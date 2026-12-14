use super::*;
use anyhow::Context;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    },
};
use zeroize::Zeroize;

// The wrapped key is local to this Windows user. It lives in the existing
// vault_key reference column, never in the portable sync snapshot.
const PREFIX: &str = "dpapi:v1:";

pub(super) fn store(account: &str, key: &[u8; 32]) -> Result<String> {
    let sealed = transform(account, key, true)?;
    Ok(format!(
        "{PREFIX}{account}:{}",
        URL_SAFE_NO_PAD.encode(&*sealed)
    ))
}

pub(super) fn load(reference: &str) -> Result<Zeroizing<Vec<u8>>> {
    let (account, encoded) = reference
        .strip_prefix(PREFIX)
        .and_then(|s| s.split_once(':'))
        .context("Expected a Windows DPAPI vault key")?;
    check_account(account)?;
    ensure!(
        !encoded.is_empty() && encoded.len() <= 16384,
        "Invalid DPAPI key"
    );
    let sealed = URL_SAFE_NO_PAD.decode(encoded)?;
    transform(account, &sealed, false)
}

fn transform(account: &str, bytes: &[u8], protect: bool) -> Result<Zeroizing<Vec<u8>>> {
    fn blob(bytes: &[u8]) -> Result<CRYPT_INTEGER_BLOB> {
        Ok(CRYPT_INTEGER_BLOB {
            cbData: bytes.len().try_into()?,
            pbData: bytes.as_ptr().cast_mut(),
        })
    }
    let input = blob(bytes)?;
    let context = format!("{SERVICE}:{account}");
    let entropy = blob(context.as_bytes())?;
    let mut output = CRYPT_INTEGER_BLOB::default();
    // SAFETY: DPAPI only reads the two input buffers, which live through this
    // call. No machine scope or interactive prompts are enabled.
    let ok = unsafe {
        if protect {
            CryptProtectData(
                &input,
                null(),
                &entropy,
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                null_mut(),
                &entropy,
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        }
    };
    if ok == 0 {
        return Err(std::io::Error::last_os_error())
            .context("Windows DPAPI vault key operation failed");
    }
    ensure!(!output.pbData.is_null(), "Missing DPAPI result");
    // SAFETY: On success DPAPI returns cbData bytes allocated by LocalAlloc.
    // Wipe its copy (including plaintext on unprotect) before freeing it once.
    unsafe {
        let buf = std::slice::from_raw_parts_mut(output.pbData, output.cbData as usize);
        let result = Zeroizing::new(buf.to_vec());
        buf.zeroize();
        LocalFree(output.pbData.cast());
        Ok(result)
    }
}

#[test]
fn dpapi_binds_the_key_to_the_reference() -> Result<()> {
    let account = "0123456789abcdef0123456789abcdef";
    let reference = store(account, &[37; 32])?;
    assert_eq!(load(&reference)?.as_slice(), &[37; 32]);
    assert!(load(&reference.replacen(account, &"a".repeat(32), 1)).is_err());
    assert!(load(account).is_err());
    assert!(load("dpapi:v1:bad:value").is_err());
    Ok(())
}
