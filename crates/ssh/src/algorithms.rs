use russh::{Preferred, cipher, kex};
use std::borrow::Cow;

// Fingerprint probes and authenticated transports must offer the same algorithms.
// russh's feature flags enable implementations, but its defaults omit NIST ECDH
// and AES-128-GCM and include extra DH groups when kex-dh is enabled.
pub(super) const PREFERRED: Preferred = Preferred {
    kex: Cow::Borrowed(&[
        kex::MLKEM768X25519_SHA256,
        kex::SNTRUP761X25519_SHA512,
        kex::SNTRUP761X25519_SHA512_OPENSSH,
        kex::CURVE25519,
        kex::CURVE25519_PRE_RFC_8731,
        kex::ECDH_SHA2_NISTP256,
        kex::ECDH_SHA2_NISTP384,
        kex::ECDH_SHA2_NISTP521,
        kex::DH_GEX_SHA256,
        kex::DH_G16_SHA512,
        kex::DH_G18_SHA512,
        kex::DH_G14_SHA256,
        kex::EXTENSION_SUPPORT_AS_CLIENT,
        kex::EXTENSION_OPENSSH_STRICT_KEX_AS_CLIENT,
    ]),
    cipher: Cow::Borrowed(&[
        cipher::CHACHA20_POLY1305,
        cipher::AES_256_GCM,
        cipher::AES_128_GCM,
        cipher::AES_256_CTR,
        cipher::AES_192_CTR,
        cipher::AES_128_CTR,
    ]),
    ..Preferred::DEFAULT
};

#[test]
fn client_offer_preserves_strict_kex_and_limits_fallbacks() {
    let preferred = PREFERRED;
    assert_eq!(
        preferred.kex.iter().map(AsRef::as_ref).collect::<Vec<_>>(),
        [
            "mlkem768x25519-sha256",
            "sntrup761x25519-sha512",
            "sntrup761x25519-sha512@openssh.com",
            "curve25519-sha256",
            "curve25519-sha256@libssh.org",
            "ecdh-sha2-nistp256",
            "ecdh-sha2-nistp384",
            "ecdh-sha2-nistp521",
            "diffie-hellman-group-exchange-sha256",
            "diffie-hellman-group16-sha512",
            "diffie-hellman-group18-sha512",
            "diffie-hellman-group14-sha256",
            "ext-info-c",
            "kex-strict-c-v00@openssh.com",
        ]
    );
    assert_eq!(
        preferred
            .cipher
            .iter()
            .map(AsRef::as_ref)
            .collect::<Vec<_>>(),
        [
            "chacha20-poly1305@openssh.com",
            "aes256-gcm@openssh.com",
            "aes128-gcm@openssh.com",
            "aes256-ctr",
            "aes192-ctr",
            "aes128-ctr",
        ]
    );
    assert_eq!(preferred.key, Preferred::DEFAULT.key);
    assert_eq!(preferred.mac, Preferred::DEFAULT.mac);
}
