use anyhow::{Result, anyhow, ensure};
use rand::Rng;
use russh::keys::{Algorithm, Error, PrivateKey, PublicKey, decode_secret_key, ssh_key};
use ssh_key::{Cipher, Kdf};
use zeroize::Zeroizing;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PrivateKeyInfo {
    pub algorithm: Option<&'static str>,
    pub encrypted: bool,
    pub public_key: Option<String>,
}

fn algorithm_name(algorithm: Algorithm) -> Option<&'static str> {
    match algorithm.as_str() {
        "ssh-ed25519" => Some("Ed25519"),
        "sk-ssh-ed25519@openssh.com" | "sk-ecdsa-sha2-nistp256@openssh.com" => Some("FIDO2"),
        "ssh-rsa" => Some("RSA"),
        kind if kind.starts_with("ecdsa-") => Some("ECDSA"),
        "ssh-dss" => Some("DSA"),
        _ => None,
    }
}

/// Inspect an importable private key, reporting its algorithm, encryption status, and
/// public component when available without unlocking.
pub fn inspect_private_key(text: &str) -> Result<PrivateKeyInfo> {
    match decode_secret_key(text, None) {
        Ok(key) => {
            let public_key = PublicKey::new(key.public_key().key_data().clone(), "")
                .to_openssh()
                .ok();
            Ok(PrivateKeyInfo {
                algorithm: algorithm_name(key.algorithm()),
                encrypted: false,
                public_key,
            })
        }
        Err(Error::KeyIsEncrypted) => {
            let (algorithm, public_key) = match PrivateKey::from_openssh(text.trim()) {
                Ok(key) => (
                    algorithm_name(key.algorithm()),
                    PublicKey::new(key.public_key().key_data().clone(), "")
                        .to_openssh()
                        .ok(),
                ),
                Err(_) => (None, None),
            };
            Ok(PrivateKeyInfo {
                algorithm,
                encrypted: true,
                public_key,
            })
        }
        Err(_) => Err(anyhow!("Incorrect format")),
    }
}

/// Accept an importable key, including a key which must be unlocked at sign-in.
pub fn validate_private_key(text: &str) -> Result<()> {
    inspect_private_key(text)
        .map(|_| ())
        .map_err(|_| anyhow!("Unable to read private key"))
}

pub(super) fn user_certificate(text: &str, public: &PublicKey) -> Result<ssh_key::Certificate> {
    let cert = ssh_key::Certificate::from_openssh(text.trim())
        .map_err(|_| anyhow!("Enter an OpenSSH user certificate."))?;
    ensure!(
        cert.cert_type().is_user(),
        "A host certificate cannot authenticate a user."
    );
    ensure!(
        cert.public_key() == public.key_data(),
        "Certificate and private key do not match."
    );
    cert.verify_signature()
        .map_err(|_| anyhow!("Invalid certificate signature."))?;
    Ok(cert)
}

pub fn validate_certificate(text: &str, private: &str) -> Result<()> {
    let public = openssh_public_key(private, None)?
        .ok_or_else(|| anyhow!("Cannot read the public key. Use an OpenSSH private key."))?;
    user_certificate(text, &PublicKey::from_openssh(&public)?)?;
    Ok(())
}

pub fn generate_ed25519_key(passphrase: &str, rounds: u32) -> Result<Zeroizing<String>> {
    let mut rng = rand::rng();
    let mut key = PrivateKey::random(&mut rng, Algorithm::Ed25519)?;
    if !passphrase.is_empty() {
        ensure!((1..=1000).contains(&rounds), "Enter 1 to 1000 rounds");
        let mut salt = vec![0; 16];
        rng.fill_bytes(&mut salt);
        key = key.encrypt_with(
            Cipher::Aes256Ctr,
            Kdf::Bcrypt { salt, rounds },
            rng.next_u32(),
            passphrase,
        )?;
    }
    Ok(key.to_openssh(Default::default())?)
}

/// OpenSSH keys expose their public component even when encrypted. Other formats may require unlocking.
pub fn openssh_public_key(text: &str, passphrase: Option<&str>) -> Result<Option<String>> {
    let key = match PrivateKey::from_openssh(text.trim()) {
        Ok(key) => key,
        Err(_) => match decode_secret_key(text, passphrase) {
            Ok(key) => key,
            Err(Error::KeyIsEncrypted) if passphrase.is_none() => return Ok(None),
            Err(_) => return Err(anyhow!("Unable to read public key")),
        },
    };
    let public = PublicKey::new(key.public_key().key_data().clone(), "");
    Ok(Some(public.to_openssh()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encrypted_generated_key_exports_its_public_component_and_unlocks() -> Result<()> {
        let passphrase = "keychain fixture";
        let material = generate_ed25519_key(passphrase, 4)?;
        validate_private_key(&material)?;
        let encrypted = PrivateKey::from_openssh(material.as_bytes())?;
        assert!(encrypted.is_encrypted());
        let unlocked = decode_secret_key(&material, Some(passphrase))?;
        assert_eq!(unlocked.algorithm(), Algorithm::Ed25519);
        let public = PublicKey::from_openssh(&openssh_public_key(&material, None)?.unwrap())?;
        assert_eq!(public.key_data(), unlocked.public_key().key_data());
        assert!(decode_secret_key(&material, Some("wrong")).is_err());

        let encrypted_info = inspect_private_key(&material)?;
        assert_eq!(encrypted_info.algorithm, Some("Ed25519"));
        assert!(encrypted_info.encrypted);
        assert!(encrypted_info.public_key.is_some());

        let plain = generate_ed25519_key("", 4)?;
        let plain_info = inspect_private_key(&plain)?;
        assert_eq!(plain_info.algorithm, Some("Ed25519"));
        assert!(!plain_info.encrypted);
        assert!(plain_info.public_key.is_some());

        assert!(inspect_private_key("not-a-private-key").is_err());
        Ok(())
    }
}
