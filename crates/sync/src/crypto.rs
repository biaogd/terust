use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use chacha20poly1305::{
    KeyInit, XChaCha20Poly1305, XNonce,
    aead::{Aead, Payload},
};
use hpke::{
    Deserializable, Kem, Serializable, aead::ChaCha20Poly1305 as A, kdf::HkdfSha256 as H,
    kem::X25519HkdfSha256 as K,
};
use ring::{
    digest, hkdf,
    signature::{self, Ed25519KeyPair, KeyPair},
};
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, Zeroizing};

pub fn encode(data: impl AsRef<[u8]>) -> String {
    B64.encode(data)
}
pub fn decode(s: &str) -> Result<Vec<u8>> {
    Ok(B64.decode(s)?)
}
pub fn hash(s: &str) -> String {
    encode(digest::digest(&digest::SHA256, s.as_bytes()))
}
pub type Key = Zeroizing<[u8; 32]>;

#[derive(Serialize, Deserialize, Clone)]
pub struct Identity(pub [u8; 32]);
impl Drop for Identity {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}
impl Identity {
    pub fn new() -> Self {
        Self(rand::random())
    }
    fn derive(&self, domain: &[u8]) -> Key {
        let mut out = Key::default();
        let prk = hkdf::Salt::new(hkdf::HKDF_SHA256, b"terust-sync-v1").extract(&self.0);
        prk.expand(&[domain], hkdf::HKDF_SHA256)
            .unwrap()
            .fill(out.as_mut())
            .unwrap();
        out
    }
    fn signing(&self) -> Ed25519KeyPair {
        Ed25519KeyPair::from_seed_unchecked(self.derive(b"sign").as_ref())
            .expect("32 byte signing seed")
    }
    pub fn id(&self) -> String {
        encode(self.signing().public_key())
    }
    pub fn sign(&self, s: &str) -> String {
        encode(self.signing().sign(s.as_bytes()))
    }
    pub fn recipient(&self) -> String {
        encode(
            K::derive_keypair(self.derive(b"receive").as_ref())
                .1
                .to_bytes(),
        )
    }
    pub fn unlock(&self, root: &str, envelope: &Envelope) -> Result<Key> {
        let (sk, pk) = K::derive_keypair(self.derive(b"receive").as_ref());
        ensure!(
            envelope.recipient == encode(pk.to_bytes()),
            "Wrong recipient"
        );
        let enc = <K as Kem>::EncappedKey::from_bytes(&decode(&envelope.enc)?)
            .ok()
            .context("Invalid envelope")?;
        let plain = Zeroizing::new(
            hpke::single_shot_open::<A, H, K>(
                &hpke::OpModeR::Base,
                &sk,
                &enc,
                root.as_bytes(),
                &decode(&envelope.sealed)?,
                self.id().as_bytes(),
            )
            .ok()
            .context("Cannot unlock Vault")?,
        );
        Ok(Zeroizing::new(plain.as_slice().try_into()?))
    }
}
pub fn verify(id: &str, msg: &str, proof: &str) -> Result<()> {
    signature::UnparsedPublicKey::new(&signature::ED25519, decode(id)?)
        .verify(msg.as_bytes(), &decode(proof)?)
        .ok()
        .context("Invalid sync signature")
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Envelope {
    pub recipient: String,
    enc: String,
    sealed: String,
}
pub fn wrap(root: &str, id: &str, recipient: &str, key: &Key) -> Result<Envelope> {
    let pk = <K as Kem>::PublicKey::from_bytes(&decode(recipient)?)
        .ok()
        .context("Invalid receiving key")?;
    let (enc, secret) = hpke::single_shot_seal::<A, H, K>(
        &hpke::OpModeS::Base,
        &pk,
        root.as_bytes(),
        key.as_ref(),
        id.as_bytes(),
    )
    .ok()
    .context("Cannot wrap key")?;
    Ok(Envelope {
        recipient: recipient.to_string(),
        enc: encode(enc.to_bytes()),
        sealed: encode(secret),
    })
}

pub fn encrypt(key: &Key, context: &str, value: &impl Serialize) -> Result<String> {
    let nonce = rand::random::<[u8; 24]>();
    let bytes = Zeroizing::new(serde_json::to_vec(value)?);
    let data = XChaCha20Poly1305::new((&**key).into())
        .encrypt(
            &XNonce::from(nonce),
            Payload {
                msg: &bytes,
                aad: context.as_bytes(),
            },
        )
        .ok()
        .context("Cannot encrypt records")?;
    let encoded = encode([nonce.as_slice(), data.as_slice()].concat());
    ensure!(
        encoded.len() <= 1_500_000,
        "Vault exceeds the encrypted snapshot limit (1.5 MB encoded)"
    );
    Ok(encoded)
}
pub fn decrypt<T: serde::de::DeserializeOwned>(key: &Key, context: &str, value: &str) -> Result<T> {
    let cipher = decode(value)?;
    ensure!(cipher.len() >= 40, "Truncated ciphertext");
    let bytes = Zeroizing::new(
        XChaCha20Poly1305::new((&**key).into())
            .decrypt(
                <&XNonce>::try_from(&cipher[..24])?,
                Payload {
                    msg: &cipher[24..],
                    aad: context.as_bytes(),
                },
            )
            .ok()
            .context("Cannot authenticate records")?,
    );
    Ok(serde_json::from_slice(&bytes)?)
}

#[test]
fn decrypts_snapshot_from_chacha20poly1305_010() -> Result<()> {
    // Written by the previous client with a synthetic key and the same AAD.
    let value = "lvIXFBJzc_I-CrC_agIXZl3Oyac9Wcp2cW5ghXqnG0uvGP_r8soef-OFBDJUwdss";
    let key = Zeroizing::new([7; 32]);
    assert_eq!(decrypt::<String>(&key, "snapshot", value)?, "sample");
    assert!(decrypt::<String>(&key, "other", value).is_err());
    Ok(())
}

#[test]
fn unlocks_v1_envelope_created_with_hpke_013() -> Result<()> {
    // Synthetic fixture made before upgrading. Re-sealing here would hide wire changes.
    let device = Identity([7; 32]);
    let envelope: Envelope = serde_json::from_str(
        r#"{
            "recipient":"QZo0i4NEjQl-rXKxpCDwHZy-CHxQCSwL24K0qiE4bEE",
            "enc":"WN8p9slnX3BGGxcdOAYLHOX1sJjTt8RhQhDUtAWUZxc",
            "sealed":"emXnBJX7Qd7r3nvoPUxx71UBMpjYXCho0IJlf2LEaz0OwHFSL91gvLoIEnMepHV1"
        }"#,
    )?;
    assert_eq!(device.recipient(), envelope.recipient);
    assert_eq!(*device.unlock("fixture-v1", &envelope)?, [9; 32]);
    assert!(device.unlock("another-root", &envelope).is_err());
    Ok(())
}
