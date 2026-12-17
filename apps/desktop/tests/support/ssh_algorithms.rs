use super::{
    assert_shell_greeting,
    auth_server::{AuthServer, GREETING, PASSWORD, USER},
};
use anyhow::{Context, Result};
use russh::{Preferred, cipher, kex};
use std::{borrow::Cow, net::Ipv4Addr, path::Path, sync::Arc};
use terust_model::{Authentication, Endpoint, KnownHosts, SshTarget};
use terust_ssh::{SshClient, server_host_key};
use terust_vault::Vault;
use zeroize::Zeroizing;

const EXCHANGES: &[kex::Name] = &[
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
];

async fn restricted_server(exchange: kex::Name) -> Result<(AuthServer, Endpoint)> {
    let server = AuthServer::with_algorithms(Preferred {
        kex: Cow::Owned(vec![exchange, kex::EXTENSION_OPENSSH_STRICT_KEX_AS_SERVER]),
        cipher: Cow::Borrowed(&[cipher::AES_128_GCM]),
        ..Preferred::DEFAULT
    })
    .await?;
    let endpoint = Endpoint {
        address: Ipv4Addr::LOCALHOST.to_string(),
        port: server.port,
    };
    Ok((server, endpoint))
}

#[tokio::test]
async fn fingerprint_and_shell_agree_for_each_exchange_with_aes128_gcm() -> Result<()> {
    for &exchange in EXCHANGES {
        eprintln!("Loopback SSH: {}", exchange.as_ref());
        let (_server, endpoint) = restricted_server(exchange).await?;
        let observed = server_host_key(&endpoint)
            .await
            .context(exchange.as_ref().to_owned())?;
        let vault = Vault::open(Path::new(":memory:"))?;
        vault.trust(&endpoint, &observed.fingerprint)?;
        let client = SshClient::new(tokio::runtime::Handle::current(), Arc::new(vault));
        let session = client.open_with_password(
            SshTarget {
                endpoint,
                username: USER.into(),
                auth: Authentication::Password,
            },
            Some(Zeroizing::new(PASSWORD.into())),
        );
        assert_shell_greeting(&session, GREETING).await?;
    }
    Ok(())
}

#[tokio::test]
async fn unlisted_dh_group_is_not_a_fallback() -> Result<()> {
    let (_server, endpoint) = restricted_server(kex::DH_G15_SHA512).await?;
    let Err(error) = server_host_key(&endpoint).await else {
        anyhow::bail!("Unexpectedly negotiated DH group 15");
    };
    assert!(
        matches!(
            error.downcast_ref::<russh::Error>(),
            Some(russh::Error::NoCommonAlgo {
                kind: russh::AlgorithmKind::Kex,
                ..
            })
        ),
        "{error:#}"
    );
    Ok(())
}

#[cfg(unix)]
fn supported_exchanges() -> Result<Vec<&'static str>> {
    // Older OpenSSH versions lack one or more hybrid names. The portable
    // fixture above always exercises the full set, including both aliases.
    let supported = std::process::Command::new("/usr/bin/ssh")
        .args(["-Q", "kex"])
        .output()?;
    anyhow::ensure!(supported.status.success(), "ssh -Q kex failed");
    let supported = String::from_utf8(supported.stdout)?;
    let mut names = Vec::new();
    for exchange in EXCHANGES {
        let name = exchange.as_ref();
        if supported.lines().any(|line| line == name) {
            names.push(name);
        } else {
            eprintln!("System OpenSSH lacks {name}");
        }
    }
    anyhow::ensure!(!names.is_empty(), "No supported OpenSSH exchanges");
    Ok(names)
}

#[cfg(unix)]
#[tokio::test]
async fn openssh_forced_exchanges_authenticate_and_transfer_data() -> Result<()> {
    use super::{connect_openssh_port, key, start_openssh};
    use std::sync::Mutex;

    let user = std::env::var("USER")?;
    for name in supported_exchanges()? {
        eprintln!("OpenSSH: {name} with aes128-gcm@openssh.com");
        let dir = tempfile::tempdir()?;
        let identity = dir.path().join("identity");
        key(&identity, "")?;
        let config = format!("KexAlgorithms {name}\nCiphers aes128-gcm@openssh.com");
        let (_server, port) = start_openssh(dir.path(), &user, &config).await?;
        let observed = server_host_key(&Endpoint {
            address: Ipv4Addr::LOCALHOST.to_string(),
            port,
        })
        .await
        .context(name)?;
        let connection = connect_openssh_port(&identity, port, user.clone())
            .await
            .context(name)?;
        assert_eq!(connection.identity().fingerprint, observed.fingerprint);
        let output = Arc::new(Mutex::new(Vec::new()));
        let capture = output.clone();
        let status = connection
            .exec("printf terust-ssh".into(), move |_, bytes| {
                capture.lock().unwrap().extend_from_slice(bytes);
            })
            .await?;
        assert_eq!(status, 0, "{name}");
        assert_eq!(*output.lock().unwrap(), b"terust-ssh", "{name}");
    }
    Ok(())
}

#[cfg(unix)]
#[tokio::test]
async fn openssh_prefers_hybrid_and_rekeys_during_sftp() -> Result<()> {
    let mut names = supported_exchanges()?;
    let preferred = names[0];
    names.reverse();
    let config = format!(
        "KexAlgorithms {}\nCiphers aes128-gcm@openssh.com\nRekeyLimit 32K\nLogLevel DEBUG2\nSubsystem sftp internal-sftp",
        names.join(",")
    );
    let dir = tempfile::tempdir()?;
    let (_server, connection) = super::connect_openssh(dir.path(), &config).await?;
    let sftp = connection.open_sftp().await?;
    let path = dir.path().join("payload");
    let path = path.to_str().unwrap();
    let payload: Vec<u8> = (0..=255).cycle().take(128 * 1024).collect();
    let files = sftp.filesystem();
    files.write(path, &payload).await?;
    let received = files.read(path).await?;
    anyhow::ensure!(received == payload, "SFTP data changed across rekey");
    sftp.close().await?;
    let log = std::fs::read_to_string(dir.path().join("server.log"))?;
    let negotiated: Vec<_> = log
        .lines()
        .filter_map(|line| {
            line.split_once("kex: algorithm: ")?
                .1
                .split_whitespace()
                .next()
        })
        .collect();
    eprintln!("OpenSSH negotiated {negotiated:?}");
    assert!(negotiated.len() >= 2, "Expected initial exchange and rekey");
    assert!(negotiated.iter().all(|&name| name == preferred));
    Ok(())
}
