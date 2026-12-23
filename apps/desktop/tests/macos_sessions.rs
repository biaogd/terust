//! Contract tests against the system shell and an isolated OpenSSH server.
#[path = "support/auth_server.rs"]
mod auth_server;
#[cfg(unix)]
#[path = "../src/workspace/mosh.rs"]
mod mosh;
#[cfg(unix)]
#[path = "support/openssh.rs"]
mod openssh;
#[cfg(unix)]
#[path = "support/sftp_permissions.rs"]
mod sftp_permissions;
#[cfg(unix)]
#[path = "support/sftp_resume.rs"]
mod sftp_resume;
#[path = "support/ssh_algorithms.rs"]
mod ssh_algorithms;

use anyhow::Result;
#[cfg(unix)]
use anyhow::{Context, ensure};
#[cfg(unix)]
use openssh::{Server, key, start_openssh};
#[cfg(unix)]
use std::process::Command;
use std::sync::Arc;
use std::{fs, net::Ipv4Addr, path::Path, time::Duration};
use tempfile::tempdir;
use terust_model::{Authentication, Endpoint, HostProfile, KnownHosts, SshTarget};
use terust_session::{
    AuthPrompt, Command as SessionCommand, Event, ExitReason, SecretKind, Session, TrustDecision,
};
use terust_ssh::SshClient;
use terust_vault::Vault;
use zeroize::Zeroizing;

async fn next(session: &Session) -> Result<Event> {
    Ok(tokio::time::timeout(Duration::from_secs(15), session.events().recv()).await??)
}

#[tokio::test]
async fn ssh_failure_distinguishes_early_eof_from_tcp_refusal() -> Result<()> {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let target = SshTarget {
        endpoint: Endpoint {
            address: Ipv4Addr::LOCALHOST.to_string(),
            port: listener.local_addr()?.port(),
        },
        username: "demo".into(),
        auth: Authentication::Password,
    };
    let vault = Vault::open(Path::new(":memory:"))?;
    let client = SshClient::new(tokio::runtime::Handle::current(), Arc::new(vault));
    let open = || {
        client.open_with_password(
            target.clone(),
            Some(Zeroizing::new("fixture-secret".into())),
        )
    };
    let session = open();
    let (mut socket, _) = tokio::time::timeout(Duration::from_secs(5), listener.accept()).await??;
    let mut greeting = String::new();
    tokio::time::timeout(
        Duration::from_secs(5),
        BufReader::new(&mut socket).read_line(&mut greeting),
    )
    .await??;
    assert!(greeting.starts_with("SSH-"));
    socket.write_all(b"private pre-banner\r\n").await?;
    socket.shutdown().await?;
    let Event::Finished(ExitReason::Failed(reason)) = next(&session).await? else {
        anyhow::bail!("Expected handshake failure");
    };
    assert!(
        reason.contains("handshake") && reason.contains("port"),
        "{reason}"
    );
    assert!(!reason.contains("fixture-secret") && !reason.contains("private pre-banner"));

    drop(listener);
    let Event::Finished(ExitReason::Failed(reason)) = next(&open()).await? else {
        anyhow::bail!("Expected TCP refusal");
    };
    assert!(reason.contains("TCP connection refused"), "{reason}");
    assert!(reason.contains(&target.endpoint.to_string()));
    assert!(!reason.contains("handshake"));
    Ok(())
}

#[tokio::test]
async fn shells_share_one_authenticated_transport_and_close_independently() -> Result<()> {
    use auth_server::{AuthServer, GREETING, PASSWORD, USER};
    use tokio::{io::copy_bidirectional, net, time::timeout};

    let server = AuthServer::start().await?;
    let upstream = (Ipv4Addr::LOCALHOST, server.port);
    let listener = net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let port = listener.local_addr()?.port();
    let relay = tokio::spawn(async move {
        let (mut client, _) = listener.accept().await?;
        let mut server = net::TcpStream::connect(upstream).await?;
        copy_bidirectional(&mut client, &mut server).await?;
        Ok::<_, anyhow::Error>(())
    });

    let vault = Vault::open(Path::new(":memory:"))?;
    let target = SshTarget {
        endpoint: Endpoint {
            address: Ipv4Addr::LOCALHOST.to_string(),
            port,
        },
        username: USER.into(),
        auth: Authentication::Password,
    };
    let client = SshClient::new(tokio::runtime::Handle::current(), Arc::new(vault));
    let (prompts, backend) = terust_session::channel();
    let connect = async {
        client
            .connect(
                target,
                Some(Zeroizing::new(PASSWORD.into())),
                &backend.events,
            )
            .await
    };
    let trust = async {
        let Event::Prompt(AuthPrompt::Trust(_, reply)) = prompts.events().recv().await? else {
            panic!("Expected the first-use fingerprint")
        };
        reply.send(TrustDecision::Save).unwrap();
        Ok::<(), anyhow::Error>(())
    };
    let (connection, ()) = timeout(Duration::from_secs(5), async {
        tokio::try_join!(connect, trust)
    })
    .await??;
    drop(prompts);
    let first = connection.open_shell();
    let surviving = connection.open_shell();
    assert_shell_greeting(&first, GREETING).await?;
    assert_shell_greeting(&surviving, GREETING).await?;

    drop(first);
    drop(connection);
    let marker = b"still-on-the-same-transport";
    surviving.send(SessionCommand::Write(marker.to_vec()))?;
    let Event::Data(bytes) = next(&surviving).await? else {
        panic!("Expected data from the surviving channel")
    };
    assert_eq!(bytes, marker);
    drop(surviving);
    timeout(Duration::from_secs(5), relay).await???;
    Ok(())
}

#[tokio::test]
async fn dropping_connection_attempt_cancels_pending_trust() -> Result<()> {
    let server = auth_server::AuthServer::start().await?;
    let vault = Vault::open(Path::new(":memory:"))?;
    let endpoint = Endpoint {
        address: Ipv4Addr::LOCALHOST.to_string(),
        port: server.port,
    };
    let target = SshTarget {
        endpoint: endpoint.clone(),
        username: auth_server::USER.into(),
        auth: Authentication::Password,
    };
    let client = SshClient::new(tokio::runtime::Handle::current(), Arc::new(vault.clone()));
    let (prompts, backend) = terust_session::channel();
    let mut pending = Box::pin(client.connect(target, None, &backend.events));
    let event = tokio::select! {
        _ = &mut pending => panic!("Connection completed before the fingerprint was accepted"),
        event = tokio::time::timeout(Duration::from_secs(5), prompts.events().recv()) => event??,
    };
    let Event::Prompt(AuthPrompt::Trust(_, mut reply)) = event else {
        panic!("Expected the first-use fingerprint")
    };
    drop(pending);
    tokio::time::timeout(Duration::from_secs(5), reply.closed()).await?;
    assert!(vault.fingerprint(&endpoint)?.is_none());
    Ok(())
}

#[tokio::test]
#[cfg_attr(target_os = "linux", ignore = "requires a disposable Secret Service")]
async fn encrypted_managed_key_authenticates_two_hosts_after_reopening_vault() -> Result<()> {
    use auth_server::{AuthServer, COMBINED_GREETING, USER, VERIFICATION_CODE};

    let identity = AuthServer::new_key()?;
    let server = AuthServer::start_combined(identity.public_key().clone()).await?;
    let dir = tempdir()?;
    let path = dir.path().join("vault.sqlite3");
    let passphrase = "test key passphrase";
    let material = identity
        .encrypt(&mut rand::rng(), passphrase)?
        .to_openssh(Default::default())?;
    terust_ssh::validate_private_key(&material)?;
    assert!(terust_ssh::validate_private_key("not a key").is_err());
    let vault = Vault::open(&path)?;
    let id = vault.import_private_key("Shared test key", &material)?;
    let other = vault.import_private_key("Replacement test key", &material)?;
    let mut profile = HostProfile {
        label: "First".into(),
        group: String::new(),
        agent_forwarding: false,
        host_chain: Vec::new(),
        ssh_theme: None,
        backspace: Default::default(),
        telnet: None,
        target: SshTarget {
            endpoint: Endpoint {
                address: Ipv4Addr::LOCALHOST.to_string(),
                port: server.port,
            },
            username: USER.into(),
            auth: Authentication::ManagedKey { id },
        },
    };
    let first = vault.save(None, &profile)?;
    let second = vault.duplicate_host(first)?;
    drop(vault);

    let vault = Arc::new(Vault::open(&path)?);
    let client = SshClient::new(tokio::runtime::Handle::current(), vault.clone())
        .with_private_keys(vault.clone());
    let hosts = vault.hosts()?;
    assert_eq!(hosts.len(), 2);
    for host in hosts {
        assert_eq!(host.profile.target.auth, Authentication::ManagedKey { id });
        let session = client.open(host.profile.target);
        if host.id == first {
            let Event::Prompt(AuthPrompt::Trust(_, reply)) = next(&session).await? else {
                panic!("Expected first-use trust")
            };
            reply.send(TrustDecision::Save).unwrap();
        }
        let Event::Prompt(AuthPrompt::Secret(SecretKind::KeyPassphrase, reply)) =
            next(&session).await?
        else {
            panic!("Expected encrypted key passphrase")
        };
        reply.send(Zeroizing::new(passphrase.into())).unwrap();
        let Event::Prompt(AuthPrompt::Challenge(_, reply)) = next(&session).await? else {
            panic!("Expected additional verification")
        };
        reply
            .send(vec![Zeroizing::new(VERIFICATION_CODE.into())])
            .unwrap();
        assert_shell_greeting(&session, COMBINED_GREETING).await?;
    }

    let stale_target = profile.target.clone();
    profile.target.auth = Authentication::ManagedKey { id: other };
    vault.save(Some(first), &profile)?;
    assert!(
        vault
            .save_prompted_password(first, &stale_target, "stale session password")
            .is_err()
    );
    profile.target.auth = Authentication::Password;
    vault.save(Some(first), &profile)?;
    let hosts = vault.hosts()?;
    assert_eq!(
        hosts
            .iter()
            .find(|host| host.id == first)
            .unwrap()
            .profile
            .target
            .auth,
        Authentication::Password
    );
    assert_eq!(
        hosts
            .iter()
            .find(|host| host.id == second)
            .unwrap()
            .profile
            .target
            .auth,
        Authentication::ManagedKey { id }
    );
    assert_eq!(vault.keys()?.len(), 2);
    assert!(
        !fs::read(path)?
            .windows(material.len())
            .any(|bytes| bytes == material.as_bytes())
    );
    Ok(())
}

#[cfg(unix)]
#[tokio::test]
async fn p2_certificate_and_optional_mosh_round_trip() -> Result<()> {
    let dir = tempdir()?;
    let user = std::env::var("USER")?;
    let ca = dir.path().join("ca");
    let identity = dir.path().join("client");
    key(&ca, "")?;
    key(&identity, "")?;
    ensure!(
        Command::new("/usr/bin/ssh-keygen")
            .arg("-q")
            .arg("-s")
            .arg(&ca)
            .args(["-I", "terust-test", "-n", &user, "-V", "-1m:+5m"])
            .arg(identity.with_extension("pub"))
            .status()?
            .success()
    );
    let private = Zeroizing::new(fs::read_to_string(&identity)?);
    let certificate = fs::read_to_string(dir.path().join("client-cert.pub"))?;
    terust_ssh::validate_certificate(&certificate, &private)?;
    assert!(
        terust_ssh::validate_certificate(&certificate, &terust_ssh::generate_ed25519_key("", 4)?)
            .is_err()
    );
    assert!(terust_ssh::validate_certificate("invalid", &private).is_err());
    // No identity.pub file exists. The server accepts only a CA-signed login.
    let config = format!("TrustedUserCAKeys {}", ca.with_extension("pub").display());
    let (_server, port) = start_openssh(dir.path(), &user, &config).await?;
    let vault = Arc::new(Vault::open(Path::new(":memory:"))?);
    let id = vault.import_key("test", &private, Some("Ed25519"), "", &certificate)?;
    assert!(vault.keys()?[0].has_certificate);
    let host = vault.save(
        None,
        &HostProfile {
            label: "certificate".into(),
            group: String::new(),
            host_chain: vec![],
            ssh_theme: None,
            telnet: None,
            backspace: Default::default(),
            agent_forwarding: false,
            target: SshTarget {
                username: user,
                endpoint: Endpoint {
                    address: "127.0.0.1".into(),
                    port,
                },
                auth: Authentication::ManagedKey { id },
            },
        },
    )?;
    let login = vault.login(host)?;
    let target = login.host.profile.target;
    let key = terust_ssh::server_host_key(&target.endpoint).await?;
    vault.trust(&target.endpoint, &key.fingerprint)?;
    let ssh = SshClient::new(tokio::runtime::Handle::current(), vault.clone())
        .for_login(login.credentials.keys.clone());
    let (_session, backend) = terust_session::channel();
    let connection = ssh.connect(target.clone(), None, &backend.events).await?;
    assert_eq!(connection.direct_peer().unwrap().port(), port);
    assert_eq!(connection.exec("true".into(), |_, _| {}).await?, 0);
    drop(connection);
    if let Ok(command) = std::env::var("TERUST_TEST_MOSH_SERVER") {
        let session = mosh::open(ssh, target, &login.credentials, command, "xterm-256color");
        let mut output = Vec::new();
        tokio::time::timeout(Duration::from_secs(20), async {
            loop {
                match next(&session).await? {
                    Event::Connected => session.send(SessionCommand::Write(
                        b"printf 'ROUND_%s\\n' TRIP; exit\r".to_vec(),
                    ))?,
                    Event::Data(bytes) => {
                        output.extend(bytes);
                        if output.windows(10).any(|s| s == b"ROUND_TRIP") {
                            return Ok::<_, anyhow::Error>(());
                        }
                    }
                    Event::Finished(reason) => {
                        anyhow::bail!("Mosh ended before the round trip: {reason:?}")
                    }
                    _ => {}
                }
            }
        })
        .await??;
    }
    Ok(())
}

#[cfg(unix)]
#[tokio::test]
#[cfg_attr(target_os = "linux", ignore = "requires a disposable Secret Service")]
async fn keychain_generated_and_imported_keys_authenticate_with_openssh() -> Result<()> {
    use terust_ssh::{generate_ed25519_key, openssh_public_key, validate_private_key};

    let dir = tempdir()?;
    let generated = generate_ed25519_key("", 100)?;
    let passphrase = "keychain test passphrase";
    let identity = dir.path().join("imported");
    key(&identity, passphrase)?;
    let imported = Zeroizing::new(fs::read_to_string(&identity)?);
    validate_private_key(&imported)?;
    let generated_public = openssh_public_key(&generated, None)?.unwrap();
    let imported_public = openssh_public_key(&imported, None)?.unwrap();
    assert_ne!(generated_public, imported_public);
    fs::write(
        dir.path().join("identity.pub"),
        format!("{generated_public}\n{imported_public}\n"),
    )?;
    let user = std::env::var("USER")?;
    let (_server, port) = start_openssh(
        dir.path(),
        &user,
        "ForceCommand /bin/echo KEYCHAIN_OPENSSH_OK",
    )
    .await?;

    let database = dir.path().join("vault.sqlite3");
    let vault = Vault::open(&database)?;
    let generated_id = vault.import_private_key("Shared key", &generated)?;
    let imported_id = vault.import_private_key("Shared key", &imported)?;
    let mut profile = HostProfile {
        label: "First host".into(),
        group: String::new(),
        agent_forwarding: false,
        host_chain: Vec::new(),
        ssh_theme: None,
        backspace: Default::default(),
        telnet: None,
        target: SshTarget {
            endpoint: Endpoint {
                address: "127.0.0.1".into(),
                port,
            },
            username: user,
            auth: Authentication::ManagedKey { id: generated_id },
        },
    };
    let first = vault.save(None, &profile)?;
    let second = vault.duplicate_host(first)?;
    vault.rename_private_key(generated_id, "Renamed shared key")?;
    assert!(vault.remove_private_key(generated_id).is_err());
    assert_eq!(vault.keys()?.len(), 2);
    drop(vault);

    let vault = Arc::new(Vault::open(&database)?);
    let ssh = SshClient::new(tokio::runtime::Handle::current(), vault.clone())
        .with_private_keys(vault.clone());
    assert!(
        vault
            .keys()?
            .iter()
            .any(|key| key.id == generated_id && key.label == "Renamed shared key")
    );
    for (index, host) in vault.hosts()?.into_iter().enumerate() {
        assert_eq!(
            host.profile.target.auth,
            Authentication::ManagedKey { id: generated_id }
        );
        let session = ssh.open(host.profile.target);
        if index == 0 {
            let Event::Prompt(AuthPrompt::Trust(_, reply)) = next(&session).await? else {
                panic!("Expected first-use host fingerprint");
            };
            reply.send(TrustDecision::Save).unwrap();
        }
        assert_shell_greeting(&session, b"KEYCHAIN_OPENSSH_OK\r\n").await?;
    }

    profile.target.auth = Authentication::ManagedKey { id: imported_id };
    vault.save(Some(second), &profile)?;
    let session = ssh.open(profile.target.clone());
    let Event::Prompt(AuthPrompt::Secret(SecretKind::KeyPassphrase, reply)) =
        next(&session).await?
    else {
        panic!("Expected encrypted private key passphrase");
    };
    reply.send(Zeroizing::new(passphrase.into())).unwrap();
    assert_shell_greeting(&session, b"KEYCHAIN_OPENSSH_OK\r\n").await?;

    profile.target.auth = Authentication::Password;
    vault.save(Some(first), &profile)?;
    vault.remove_private_key(generated_id)?;
    assert_eq!(vault.keys()?[0].id, imported_id);
    assert!(vault.hosts()?.iter().any(|host| {
        host.id == second
            && host.profile.target.auth == Authentication::ManagedKey { id: imported_id }
    }));
    Ok(())
}

#[tokio::test]
#[cfg_attr(target_os = "linux", ignore = "requires a disposable Secret Service")]
async fn password_login_recovers_after_replacing_a_rejected_saved_password() -> Result<()> {
    use auth_server::{AuthServer, GREETING, PASSWORD, USER};
    let server = AuthServer::start().await?;
    let dir = tempdir()?;
    let path = dir.path().join("vault.sqlite3");
    let vault = Vault::open(&path)?;
    let profile = HostProfile {
        label: "Password QA".into(),
        group: String::new(),
        agent_forwarding: false,
        host_chain: Vec::new(),
        ssh_theme: None,
        backspace: Default::default(),
        telnet: None,
        target: SshTarget {
            endpoint: Endpoint {
                address: Ipv4Addr::LOCALHOST.to_string(),
                port: server.port,
            },
            username: USER.into(),
            auth: Authentication::Password,
        },
    };
    let id = vault.save(None, &profile)?;
    let client = SshClient::new(tokio::runtime::Handle::current(), Arc::new(vault.clone()));
    for decision in [TrustDecision::Once, TrustDecision::Save] {
        let prompted = client.open(profile.target.clone());
        let Event::Prompt(AuthPrompt::Trust(details, accept)) = next(&prompted).await? else {
            panic!("Expected first-use host-key prompt")
        };
        accept.send(decision).unwrap();
        let Event::Prompt(AuthPrompt::Secret(SecretKind::Password, answer)) =
            next(&prompted).await?
        else {
            panic!("Expected password prompt")
        };
        answer.send(Zeroizing::new(PASSWORD.into())).unwrap();
        assert_shell_greeting(&prompted, GREETING).await?;
        assert_eq!(
            vault.fingerprint(&profile.target.endpoint)?.as_deref(),
            (decision == TrustDecision::Save).then_some(details.fingerprint.as_str())
        );
    }

    let mut changed_target = profile.target.clone();
    changed_target.username = "different-login".into();
    assert!(
        vault
            .save_prompted_password(id, &changed_target, PASSWORD)
            .is_err()
    );
    assert!(vault.password(id)?.is_none());
    vault.save_prompted_password(id, &profile.target, PASSWORD)?;
    assert!(
        vault
            .save_prompted_password(id, &profile.target, "incorrect")
            .is_err()
    );
    drop(client);
    drop(vault);
    let vault = Vault::open(&path)?;
    let saved = vault
        .hosts()?
        .pop()
        .expect("Saved host after reopening Vault");
    assert_eq!(saved.id, id);
    let client = SshClient::new(tokio::runtime::Handle::current(), Arc::new(vault.clone()));
    let saved_password = client.open_with_password(saved.profile.target, vault.password(id)?);
    assert_shell_greeting(&saved_password, GREETING).await?;

    vault.save_with_password(Some(id), &profile, Some("incorrect"))?;
    let rejected = client.open_with_password(profile.target.clone(), vault.password(id)?);
    let Event::Finished(ExitReason::Failed(message)) = next(&rejected).await? else {
        panic!("Expected saved password rejection")
    };
    assert!(message.contains("Authentication failed"), "{message}");

    vault.save_with_password(Some(id), &profile, Some(PASSWORD))?;
    let hosts = vault.hosts()?;
    assert_eq!(hosts.len(), 1);
    assert_eq!(hosts[0].id, id);
    let retried = client.open_with_password(hosts[0].profile.target.clone(), vault.password(id)?);
    assert_shell_greeting(&retried, GREETING).await
}

#[tokio::test]
async fn keyboard_interactive_retries_handles_multiple_rounds_and_cancels() -> Result<()> {
    use auth_server::{AuthServer, INTERACTIVE_GREETING, USER};
    let server = AuthServer::start_interactive().await?;
    let vault = Vault::open(Path::new(":memory:"))?;
    let target = SshTarget {
        endpoint: Endpoint {
            address: Ipv4Addr::LOCALHOST.to_string(),
            port: server.port,
        },
        username: USER.into(),
        auth: Authentication::Password,
    };
    let client = SshClient::new(tokio::runtime::Handle::current(), Arc::new(vault));
    let cancelled = client.open(target.clone());
    let Event::Prompt(AuthPrompt::Trust(_, accept)) = next(&cancelled).await? else {
        panic!("Expected first-use host-key prompt")
    };
    accept.send(TrustDecision::Save).unwrap();
    let Event::Prompt(AuthPrompt::Challenge(challenge, reply)) = next(&cancelled).await? else {
        panic!("Expected keyboard-interactive fields after the automatic acknowledgement")
    };
    assert_eq!(challenge.name, "Lab sign-in");
    assert_eq!(challenge.fields.len(), 2);
    drop(reply);
    assert!(matches!(
        next(&cancelled).await?,
        Event::Finished(ExitReason::Failed(message)) if message == "Authentication cancelled"
    ));

    // The configured password must never fill a keyboard-interactive prompt.
    let session = client.open_with_password(target, Some(Zeroizing::new("unrelated".into())));
    for code in ["wrong", "lab-secret"] {
        let Event::Prompt(AuthPrompt::Challenge(challenge, reply)) = next(&session).await? else {
            panic!("Expected two fields")
        };
        assert_eq!(challenge.fields.len(), 2);
        assert_eq!(challenge.fields[0].label, "Lab identifier");
        assert!(challenge.fields[0].echo);
        assert_eq!(challenge.fields[1].label, "Access code");
        assert!(!challenge.fields[1].echo);
        reply
            .send(vec![
                Zeroizing::new("qa-lab".into()),
                Zeroizing::new(code.into()),
            ])
            .unwrap();
    }
    let Event::Prompt(AuthPrompt::Challenge(second, reply)) = next(&session).await? else {
        panic!("Expected second verification round")
    };
    assert_eq!(second.fields.len(), 1);
    assert_eq!(second.fields[0].label, "Verification code");
    assert!(!second.fields[0].echo);
    reply.send(vec![Zeroizing::new("024681".into())]).unwrap();
    assert_shell_greeting(&session, INTERACTIVE_GREETING).await
}

#[tokio::test]
async fn verified_public_key_still_requires_keyboard_interactive() -> Result<()> {
    use auth_server::{AuthServer, COMBINED_GREETING, USER, VERIFICATION_CODE};
    let mut identity = AuthServer::new_key()?;
    identity.set_comment("Local test identity");
    let server = AuthServer::start_combined(identity.public_key().clone()).await?;
    let dir = tempdir()?;
    let valid_path = dir.path().join("identity");
    let invalid_path = dir.path().join("different-identity");
    identity.write_openssh_file(&valid_path, Default::default())?;
    AuthServer::new_key()?.write_openssh_file(&invalid_path, Default::default())?;
    let vault = Vault::open(Path::new(":memory:"))?;
    let client = SshClient::new(tokio::runtime::Handle::current(), Arc::new(vault.clone()));
    let dial = |path: &Path| {
        client.open(SshTarget {
            endpoint: Endpoint {
                address: Ipv4Addr::LOCALHOST.to_string(),
                port: server.port,
            },
            username: USER.into(),
            auth: Authentication::PrivateKey {
                path: path.display().to_string(),
            },
        })
    };
    let denied = dial(&invalid_path);
    let Event::Prompt(AuthPrompt::Trust(_, accept)) = next(&denied).await? else {
        panic!("Expected first-use host key")
    };
    accept.send(TrustDecision::Save).unwrap();
    assert!(matches!(
        next(&denied).await?,
        Event::Finished(ExitReason::Failed(message)) if message.contains("Authentication failed")
    ));

    for codes in [&["wrong-code", VERIFICATION_CODE][..], &[VERIFICATION_CODE]] {
        let session = dial(&valid_path);
        for code in codes {
            let Event::Prompt(AuthPrompt::Challenge(challenge, reply)) = next(&session).await?
            else {
                panic!("Every new connection must request a fresh second factor")
            };
            assert_eq!(challenge.name, "Lab sign-in");
            assert_eq!(
                challenge.instructions,
                "Public key accepted. Enter the verification code."
            );
            assert_eq!(challenge.fields.len(), 1);
            assert_eq!(challenge.fields[0].label, "Verification code");
            assert!(!challenge.fields[0].echo);
            reply.send(vec![Zeroizing::new((*code).into())]).unwrap();
        }
        assert_shell_greeting(&session, COMBINED_GREETING).await?;
    }
    Ok(())
}

async fn assert_shell_greeting(session: &Session, expected: &[u8]) -> Result<()> {
    assert!(matches!(next(session).await?, Event::Connected));
    let mut output = Vec::new();
    while output.len() < expected.len() {
        let Event::Data(bytes) = next(session).await? else {
            panic!("Expected SSH channel output")
        };
        output.extend(bytes);
    }
    assert_eq!(output, expected);
    Ok(())
}

#[tokio::test]
async fn imported_known_host_is_verified_on_connect_and_forgotten_per_port() -> Result<()> {
    use auth_server::{AuthServer, GREETING, PASSWORD, USER};
    let key = AuthServer::new_key()?;
    let server = AuthServer::start_on(0, key.clone()).await?;
    let dir = tempdir()?;
    let path = dir.path().join("vault.sqlite3");
    let endpoint = Endpoint {
        address: "127.0.0.1".into(),
        port: server.port,
    };
    let input = format!(
        "[127.0.0.1]:{} {}\n",
        server.port,
        key.public_key().to_openssh()?
    );
    let entries = terust_import::known_hosts(input.as_bytes())?.entries;
    {
        let vault = Vault::open(&path)?;
        assert_eq!(vault.import_known_hosts(&entries)?, 1);
        assert_eq!(vault.import_known_hosts(&entries)?, 0);
        let mut conflict = entries.clone();
        conflict[0].fingerprint = "SHA256:different".into();
        assert_eq!(vault.import_known_hosts(&conflict)?, 0);
    }
    let vault = Vault::open(&path)?;
    assert_eq!(vault.known_hosts()?, entries);
    let client = SshClient::new(tokio::runtime::Handle::current(), Arc::new(vault.clone()));
    let dial = || {
        client.open_with_password(
            SshTarget {
                endpoint: endpoint.clone(),
                username: USER.into(),
                auth: Authentication::Password,
            },
            Some(Zeroizing::new(PASSWORD.into())),
        )
    };
    assert_shell_greeting(&dial(), GREETING).await?;
    vault.forget_known_hosts(&entries)?;
    let session = dial();
    let Event::Prompt(AuthPrompt::Trust(info, answer)) = next(&session).await? else {
        panic!("Removed pin was still trusted");
    };
    assert_eq!(info.fingerprint, entries[0].fingerprint);
    answer.send(TrustDecision::Once).unwrap();
    assert_shell_greeting(&session, GREETING).await?;
    assert!(vault.known_hosts()?.is_empty());
    Ok(())
}

#[tokio::test]
async fn reconnect_verifies_each_ports_host_key_after_service_restart() -> Result<()> {
    use auth_server::{AuthServer, GREETING, PASSWORD, USER};
    let key = AuthServer::new_key()?;
    let first = AuthServer::start_on(0, key.clone()).await?;
    let other = AuthServer::start().await?;
    let vault = Vault::open(Path::new(":memory:"))?;
    let client = SshClient::new(tokio::runtime::Handle::current(), Arc::new(vault.clone()));
    let dial = |port| {
        client.open_with_password(
            SshTarget {
                endpoint: Endpoint {
                    address: Ipv4Addr::LOCALHOST.to_string(),
                    port,
                },
                username: USER.into(),
                auth: Authentication::Password,
            },
            Some(Zeroizing::new(PASSWORD.into())),
        )
    };
    let a = dial(first.port);
    let b = dial(other.port);
    for session in [&a, &b] {
        let Event::Prompt(AuthPrompt::Trust(_, accept)) = next(session).await? else {
            panic!("Each port must have its own first-use prompt")
        };
        accept.send(TrustDecision::Save).unwrap();
        assert_shell_greeting(session, GREETING).await?;
    }
    let saved = vault.known_hosts()?;
    assert_eq!(saved.len(), 2);
    assert_ne!(saved[0].fingerprint, saved[1].fingerprint);
    let port = first.port;
    first.stop().await?;
    assert!(matches!(
        next(&a).await?,
        Event::Finished(ExitReason::Disconnected)
    ));
    let offline = dial(port);
    assert!(matches!(
        next(&offline).await?,
        Event::Finished(ExitReason::Failed(message)) if message.contains("Could not reach SSH server")
    ));
    let restored = AuthServer::start_on(port, key).await?;
    let reconnected = dial(port);
    assert_shell_greeting(&reconnected, GREETING).await?;
    restored.stop().await?;
    let _rotated = AuthServer::start_on(port, AuthServer::new_key()?).await?;
    let entry = saved
        .iter()
        .find(|host| host.endpoint.port == port)
        .unwrap();
    let remaining = saved
        .iter()
        .find(|host| host.endpoint.port == other.port)
        .unwrap();
    let stale = dial(port);
    let Event::Prompt(AuthPrompt::Trust(_, stale_answer)) = next(&stale).await? else {
        panic!("Expected a host key change prompt")
    };
    for decision in [
        TrustDecision::Reject,
        TrustDecision::Once,
        TrustDecision::Save,
    ] {
        let session = dial(port);
        let Event::Prompt(AuthPrompt::Trust(details, answer)) = next(&session).await? else {
            panic!("The rotated key must be confirmed before authentication")
        };
        assert_eq!(
            details.previous_fingerprint.as_deref(),
            Some(entry.fingerprint.as_str())
        );
        assert_ne!(details.fingerprint, entry.fingerprint);
        answer.send(decision).unwrap();
        if decision == TrustDecision::Reject {
            assert!(matches!(next(&session).await?,
                Event::Finished(ExitReason::Failed(message)) if message.contains("Host key changed")));
        } else {
            assert_shell_greeting(&session, GREETING).await?;
        }
        let expected = if decision == TrustDecision::Save {
            &details.fingerprint
        } else {
            &entry.fingerprint
        };
        assert_eq!(vault.fingerprint(&entry.endpoint)?.as_ref(), Some(expected));
    }
    stale_answer.send(TrustDecision::Save).unwrap();
    assert!(
        matches!(next(&stale).await?, Event::Finished(ExitReason::Failed(message))
        if message.contains("saved fingerprint already changed"))
    );
    assert!(vault.forget_known_host(entry).is_err());
    let new_pin = vault
        .known_hosts()?
        .into_iter()
        .find(|host| host.endpoint == entry.endpoint)
        .unwrap();
    vault.forget_known_host(&new_pin)?;
    assert_eq!(vault.known_hosts()?, vec![remaining.clone()]);
    let renewed = dial(port);
    let Event::Prompt(AuthPrompt::Trust(_, accept)) = next(&renewed).await? else {
        panic!("Forgetting a fingerprint must require explicit trust again")
    };
    accept.send(TrustDecision::Save).unwrap();
    assert_shell_greeting(&renewed, GREETING).await?;
    assert_eq!(
        vault.fingerprint(&remaining.endpoint)?.as_deref(),
        Some(remaining.fingerprint.as_str())
    );
    Ok(())
}

#[tokio::test]
async fn silent_transport_times_out_then_reconnects_at_the_same_endpoint() -> Result<()> {
    use auth_server::{AuthServer, GREETING, PASSWORD, USER};
    use tokio::{io::copy_bidirectional, net, sync::oneshot, time};

    let server = AuthServer::start().await?;
    let upstream = (Ipv4Addr::LOCALHOST, server.port);
    let listener = net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let port = listener.local_addr()?.port();
    let (cut, cut_signal) = oneshot::channel::<oneshot::Sender<()>>();
    let relay = tokio::spawn(async move {
        let (mut old_client, _) = listener.accept().await?;
        let mut old_server = net::TcpStream::connect(upstream).await?;
        tokio::select! {
            signal = cut_signal => { signal?.send(()).ok(); }
            transferred = copy_bidirectional(&mut old_client, &mut old_server) => {
                anyhow::bail!("Original connection ended before the simulated outage: {transferred:?}");
            }
        }
        // Keep the original sockets open and stop forwarding their traffic.
        let (mut new_client, _) = listener.accept().await?;
        let mut new_server = net::TcpStream::connect(upstream).await?;
        copy_bidirectional(&mut new_client, &mut new_server).await?;
        Ok::<_, anyhow::Error>(())
    });

    let vault = Vault::open(Path::new(":memory:"))?;
    let endpoint = Endpoint {
        address: Ipv4Addr::LOCALHOST.to_string(),
        port,
    };
    let client = SshClient::new(tokio::runtime::Handle::current(), Arc::new(vault.clone()));
    let dial = || {
        client.open_with_password(
            SshTarget {
                endpoint: endpoint.clone(),
                username: USER.into(),
                auth: Authentication::Password,
            },
            Some(Zeroizing::new(PASSWORD.into())),
        )
    };
    let original = dial();
    let Event::Prompt(AuthPrompt::Trust(_, accept)) = next(&original).await? else {
        panic!("Expected first-use host key")
    };
    accept.send(TrustDecision::Save).unwrap();
    assert_shell_greeting(&original, GREETING).await?;
    let trusted = vault
        .fingerprint(&endpoint)?
        .expect("saved server fingerprint");

    let (stalled, wait_until_stalled) = oneshot::channel();
    cut.send(stalled).unwrap();
    wait_until_stalled.await?;
    time::pause();
    // Three unanswered probes at 5, 10 and 15 seconds. The next tick
    // reports the loss, even when the local TCP socket is still open.
    let early = time::timeout(Duration::from_secs(18), original.events().recv()).await;
    let expired = time::timeout(Duration::from_secs(4), original.events().recv()).await;
    time::resume();
    assert!(
        early.is_err(),
        "An idle connection closed before the keepalive deadline"
    );
    assert!(matches!(expired??, Event::Finished(ExitReason::TimedOut)));
    assert_eq!(
        vault.fingerprint(&endpoint)?.as_deref(),
        Some(trusted.as_str())
    );
    let restored = dial();
    assert_shell_greeting(&restored, GREETING).await?;
    assert_eq!(
        vault.fingerprint(&endpoint)?.as_deref(),
        Some(trusted.as_str())
    );
    drop(restored);
    time::timeout(Duration::from_secs(5), relay).await???;
    Ok(())
}

#[tokio::test]
async fn ssh_path_probe_checks_the_transport_without_shell_input() -> Result<()> {
    use auth_server::{AuthServer, GREETING, PASSWORD, USER};
    let server = AuthServer::start().await?;
    let vault = Vault::open(Path::new(":memory:"))?;
    let client = SshClient::new(tokio::runtime::Handle::current(), Arc::new(vault));
    let (session, probe) = client.open_interactive(
        SshTarget {
            endpoint: Endpoint {
                address: Ipv4Addr::LOCALHOST.to_string(),
                port: server.port,
            },
            username: USER.into(),
            auth: Authentication::Password,
        },
        Some(Zeroizing::new(PASSWORD.into())),
        "xterm-256color",
    );
    let Event::Prompt(AuthPrompt::Trust(_, accept)) = next(&session).await? else {
        panic!("Expected first-use host key");
    };
    accept.send(TrustDecision::Once).unwrap();
    assert_shell_greeting(&session, GREETING).await?;
    let probe = probe.await?;
    assert!(probe.peer.ip().is_loopback());
    for _ in 0..2 {
        assert!(tokio::time::timeout(Duration::from_secs(5), probe.ping()).await?);
    }
    session.send(SessionCommand::Write(b"still connected".to_vec()))?;
    let Event::Data(echo) = next(&session).await? else {
        panic!("Expected original shell to echo input")
    };
    assert_eq!(echo, b"still connected");
    probe.expire();
    assert!(matches!(
        next(&session).await?,
        Event::Finished(ExitReason::TimedOut)
    ));
    Ok(())
}

#[cfg(windows)]
#[tokio::test]
async fn conpty_accepts_input_resize_and_reports_exit() -> Result<()> {
    let session = terust_pty::open()?;
    let mut screen = terust_terminal::Screen::new(80, 24);
    // ConPTY requests a cursor position before the first prompt. Reply using
    // the same VT parser as the desktop before writing any command bytes.
    async fn wait_for(
        session: &Session,
        screen: &mut terust_terminal::Screen,
        text: &str,
    ) -> Result<()> {
        tokio::time::timeout(Duration::from_secs(12), async {
            loop {
                let Event::Data(bytes) = session.events().recv().await? else {
                    anyhow::bail!("ConPTY closed before displaying {text}");
                };
                let reply = screen.feed(&bytes);
                if !reply.is_empty() {
                    session.send(SessionCommand::Write(reply))?;
                }
                screen.find(text, terust_terminal::Find::Newest);
                if screen.selection().as_deref() == Some(text) {
                    return Ok(());
                }
            }
        })
        .await
        .map_err(|_| anyhow::anyhow!("ConPTY timed out waiting for {text}"))?
    }
    wait_for(&session, &mut screen, ">").await?;
    screen.resize(103, 37);
    session.send(SessionCommand::Resize {
        columns: 103,
        rows: 37,
    })?;
    session.send(SessionCommand::Write(
        b"echo TERUST_%TERM%_READY\r".to_vec(),
    ))?;
    wait_for(&session, &mut screen, "TERUST_xterm-256color_READY").await?;
    tokio::time::timeout(Duration::from_secs(20), async {
        session.send(SessionCommand::Write(b"exit 7\r".to_vec()))?;
        loop {
            if let Event::Finished(reason) = next(&session).await? {
                assert_eq!(reason, ExitReason::Exited(7));
                return Ok(());
            }
        }
    })
    .await?
}

#[cfg(unix)]
async fn verify_term(session: &Session, expected: &str) -> Result<()> {
    session.send(SessionCommand::Write(
        b"printf 'TERM_PROBE=%s\\n' \"$TERM\"\r".to_vec(),
    ))?;
    let mut output = Vec::new();
    loop {
        match next(session).await? {
            Event::Data(data) => output.extend(data),
            Event::Finished(s) => anyhow::bail!("Shell exited before TERM probe: {s:?}"),
            _ => {}
        }
        if String::from_utf8_lossy(&output).contains(&format!("TERM_PROBE={expected}")) {
            return Ok(());
        }
        ensure!(output.len() < 65536, "Unexpected TERM response");
    }
}

#[cfg(unix)]
#[tokio::test]
async fn local_shell_respects_selected_terminal_emulation() -> Result<()> {
    let session = terust_pty::open_with_term("vt100")?;
    verify_term(&session, "vt100").await
}

#[cfg(unix)]
async fn exercise_shell(session: &Session) -> Result<()> {
    // Wait until the shell has finished restoring the terminal after Vim
    // and is inside the same foreground command that will query its size.
    session.send(SessionCommand::Write(
        b"printf 'RESIZE_%s\\n' READY; read -r input; printf 'RESULT=%s/%s\\n' \"$input\" 42; stty size; exit 7\r".to_vec(),
    ))?;
    let mut bytes = Vec::new();
    let marker = b"RESIZE_READY";
    while !bytes.windows(marker.len()).any(|s| s == marker) {
        match next(session).await? {
            Event::Data(chunk) => bytes.extend(chunk),
            Event::Finished(status) => anyhow::bail!("Shell ended before resize: {status:?}"),
            _ => {}
        }
        ensure!(bytes.len() < 65536, "Unexpected shell output before resize");
    }
    session.send(SessionCommand::Resize {
        columns: 91,
        rows: 33,
    })?;
    session.send(SessionCommand::Write(b"ready\r".to_vec()))?;
    loop {
        match next(session).await? {
            Event::Data(chunk) => bytes.extend(chunk),
            Event::Finished(status) => {
                assert_eq!(status, ExitReason::Exited(7));
                break;
            }
            _ => {}
        }
    }
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("RESULT=ready/42"), "{text}");
    assert!(text.contains("33 91"), "{text}");
    let mut screen = terust_terminal::Screen::new(91, 33);
    screen.feed(&bytes);
    screen.find("result=ready/42", terust_terminal::Find::Newest);
    assert_eq!(screen.selection().as_deref(), Some("RESULT=ready/42"));
    Ok(())
}

#[cfg(unix)]
#[tokio::test]
async fn local_shell_transmits_input_resize_output_and_exit() -> Result<()> {
    exercise_shell(&terust_pty::open()?).await
}

#[cfg(unix)]
#[tokio::test]
async fn vim_wheel_scrolls_in_local_and_openssh_sessions() -> Result<()> {
    use terust_terminal::Screen;

    async fn wait_for_row(session: &Session, screen: &mut Screen, expected: &str) -> Result<()> {
        tokio::time::timeout(Duration::from_secs(8), async {
            loop {
                let bytes = match session.events().recv().await? {
                    Event::Connected => continue,
                    Event::Data(bytes) => bytes,
                    _ => anyhow::bail!("Vim session ended before displaying {expected}"),
                };
                let reply = screen.feed(&bytes);
                if !reply.is_empty() {
                    session.send(SessionCommand::Write(reply))?;
                }
                let row: String = screen
                    .cells()
                    .take_while(|c| c.row == 0)
                    .map(|c| c.glyph)
                    .collect();
                if row.trim_end() == expected {
                    return Ok(());
                }
            }
        })
        .await
        .with_context(|| format!("Timed out waiting for first Vim row {expected}"))?
    }

    let dir = tempdir()?;
    let (_server, connection) = connect_openssh(dir.path(), "ForceCommand /bin/sh -i").await?;
    for session in [terust_pty::open()?, connection.open_shell()] {
        let mut screen = Screen::new(80, 24);
        session.send(SessionCommand::Write(
            b"/usr/bin/vim -Nu NONE -i NONE -n -c 'set mouse=a ttymouse=sgr' -c 'call setline(1, range(101, 280))'\r".to_vec(),
        ))?;
        wait_for_row(&session, &mut screen, "101").await?;
        for (lines, expected) in [(-1, "104"), (1, "101")] {
            let bytes = screen
                .wheel_input(lines, 3, 5, Default::default())
                .context("Vim did not request wheel input")?;
            ensure!(bytes.starts_with(b"\x1b[<"), "Expected an SGR mouse report");
            session.send(SessionCommand::Write(bytes))?;
            wait_for_row(&session, &mut screen, expected).await?;
        }
        session.send(SessionCommand::Write(b":qa!\r".to_vec()))?;
    }
    Ok(())
}

#[cfg(unix)]
#[tokio::test]
async fn local_vim_displays_wide_and_combining_input_and_restores_the_shell() -> Result<()> {
    let session = terust_pty::open()?;
    let mut screen = terust_terminal::Screen::new(80, 24);
    session.send(SessionCommand::Write(
        b"LC_ALL=en_US.UTF-8 /usr/bin/vim -Nu NONE -i NONE -n -c 'call setline(1, \"VIM_\".\"PROBE\")'; printf 'VIM_%s\\n' RETURNED\r"
            .to_vec(),
    ))?;
    let wait_until = |screen: &terust_terminal::Screen, line: &str| {
        screen
            .cells()
            .filter(|cell| cell.row == 0 && !cell.hidden)
            .flat_map(|cell| std::iter::once(cell.glyph).chain(cell.combining.iter().copied()))
            .collect::<String>()
            .starts_with(line)
    };
    for (input, expected) in [
        (None, "VIM_PROBE"),
        (Some("gg0i中界e\u{301}\x1b"), "中界e\u{301}VIM_PROBE"),
    ] {
        if let Some(input) = input {
            session.send(SessionCommand::Write(input.as_bytes().to_vec()))?;
        }
        tokio::time::timeout(Duration::from_secs(5), async {
            while !wait_until(&screen, expected) {
                let Event::Data(bytes) = session.events().recv().await? else {
                    anyhow::bail!("Vim session ended before displaying its buffer");
                };
                let reply = screen.feed(&bytes);
                if !reply.is_empty() {
                    session.send(SessionCommand::Write(reply))?;
                }
            }
            Ok::<_, anyhow::Error>(())
        })
        .await
        .with_context(|| format!("Timed out waiting for Vim buffer {expected:?}"))??;
    }
    session.send(SessionCommand::Write(b":qa!\r".to_vec()))?;
    let mut returned = Vec::new();
    tokio::time::timeout(Duration::from_secs(5), async {
        while !returned
            .windows(b"VIM_RETURNED".len())
            .any(|w| w == b"VIM_RETURNED")
        {
            let Event::Data(bytes) = session.events().recv().await? else {
                anyhow::bail!("PTY ended before returning to the shell");
            };
            returned.extend(bytes);
        }
        Ok::<_, anyhow::Error>(())
    })
    .await
    .context("Vim did not return to the login shell")??;
    exercise_shell(&session).await
}

#[tokio::test]
async fn ssh_echo_can_drain_output_while_pasting_more_than_one_channel_window() -> Result<()> {
    use auth_server::{AuthServer, GREETING, PASSWORD, USER};

    let server = AuthServer::start().await?;
    let vault = Vault::open(Path::new(":memory:"))?;
    let target = SshTarget {
        endpoint: Endpoint {
            address: Ipv4Addr::LOCALHOST.to_string(),
            port: server.port,
        },
        username: USER.into(),
        auth: Authentication::Password,
    };
    let client = SshClient::new(tokio::runtime::Handle::current(), Arc::new(vault));
    let session = client.open_with_password(target, Some(Zeroizing::new(PASSWORD.into())));
    let Event::Prompt(AuthPrompt::Trust(_, reply)) = next(&session).await? else {
        panic!("Expected the test server fingerprint")
    };
    reply.send(TrustDecision::Once).unwrap();
    assert_shell_greeting(&session, GREETING).await?;
    let text = "中文e\u{301}\n".repeat(512 * 1024);
    let mut screen = terust_terminal::Screen::new(80, 24);
    screen.feed(b"\x1b[?2004h");
    let paste = screen.paste(&text).expect("bracketed paste enabled");
    session.send(SessionCommand::Write(paste.clone()))?;
    tokio::time::timeout(Duration::from_secs(15), async {
        let mut offset = 0;
        while offset < paste.len() {
            let Event::Data(bytes) = session.events().recv().await? else {
                anyhow::bail!("SSH channel ended before completing the paste");
            };
            assert_eq!(
                paste.get(offset..offset + bytes.len()),
                Some(bytes.as_slice())
            );
            offset += bytes.len();
        }
        Ok::<_, anyhow::Error>(())
    })
    .await??;
    Ok(())
}

#[tokio::test]
async fn host_group_port_inheritance_and_override_dial_the_selected_service() -> Result<()> {
    use auth_server::{AuthServer, PASSWORD, USER};
    use terust_model::HostGroup;

    let parent_service = AuthServer::start().await?;
    let override_service = AuthServer::start().await?;
    let vault = Vault::open(Path::new(":memory:"))?;
    vault.save_host_group(
        &HostGroup {
            name: "Parent".into(),
            parent: None,
            ssh_port: Some(parent_service.port),
        },
        false,
    )?;
    vault.save_host_group(
        &HostGroup {
            name: "Child".into(),
            parent: Some("Parent".into()),
            ssh_port: None,
        },
        false,
    )?;
    assert_eq!(vault.group_ssh_port("Child")?, parent_service.port);
    assert_eq!(vault.group_ssh_port("")?, 22);
    let mut profile = HostProfile {
        label: "Test host".into(),
        group: "Child".into(),
        target: SshTarget {
            endpoint: Endpoint {
                address: Ipv4Addr::LOCALHOST.to_string(),
                port: 22,
            },
            username: USER.into(),
            auth: Authentication::Password,
        },
        ssh_theme: None,
        agent_forwarding: false,
        host_chain: Vec::new(),
        telnet: None,
        backspace: Default::default(),
    };
    let host = vault.save_host_edit(None, &profile, true, None, None, None)?;
    let client = SshClient::new(tokio::runtime::Handle::current(), Arc::new(vault.clone()));
    for (explicit, expected) in [
        (false, parent_service.port),
        (true, override_service.port),
        (false, parent_service.port),
    ] {
        profile.target.endpoint.port = if explicit { override_service.port } else { 22 };
        vault.save_host_edit(Some(host), &profile, !explicit, None, None, None)?;
        let mut target = profile.target.clone();
        target.endpoint.port = vault.ssh_port(host)?;
        assert_eq!(target.endpoint.port, expected);
        let session = client.open_with_password(target, Some(Zeroizing::new(PASSWORD.into())));
        let Event::Prompt(AuthPrompt::Trust(details, answer)) = next(&session).await? else {
            anyhow::bail!("Expected a trust prompt at the resolved endpoint");
        };
        assert_eq!(details.endpoint, format!("127.0.0.1:{expected}"));
        answer.send(TrustDecision::Once).unwrap();
        loop {
            match next(&session).await? {
                Event::Connected => break,
                Event::Data(_) => {}
                Event::Finished(reason) => {
                    anyhow::bail!("Could not log in over the resolved port: {reason:?}")
                }
                _ => anyhow::bail!("Unexpected event while connecting to the resolved port"),
            }
        }
    }
    Ok(())
}

#[cfg(unix)]
#[tokio::test]
async fn sftp_uses_existing_authentication_and_closes_without_interrupting_shell() -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    use terust_ssh::sftp::{SftpError, StatusCode};

    let dir = tempdir()?;
    let dir = dir.path();
    let (_server, connection) = connect_openssh(dir, "Subsystem sftp internal-sftp").await?;
    let shell = connection.open_shell();
    let sftp = connection.open_sftp().await?;
    let files = sftp.filesystem();
    let root = dir.join("files");
    fs::create_dir(&root)?;
    let initial = root.join("中文.txt");
    fs::write(&initial, b"SFTP fixture")?;
    assert!(
        files
            .read_dir(root.to_str().unwrap())
            .await?
            .any(|entry| entry.file_name() == "中文.txt")
    );
    let subdirectory = root.join("subdirectory");
    files.create_dir(subdirectory.to_str().unwrap()).await?;
    let moved = subdirectory.join("renamed.txt");
    files
        .rename(initial.to_str().unwrap(), moved.to_str().unwrap())
        .await?;
    assert_eq!(fs::read(&moved)?, b"SFTP fixture");
    files.remove_file(moved.to_str().unwrap()).await?;

    fs::set_permissions(&subdirectory, fs::Permissions::from_mode(0o000))?;
    let blocked = files.read_dir(subdirectory.to_str().unwrap()).await;
    fs::set_permissions(&subdirectory, fs::Permissions::from_mode(0o700))?;
    assert!(
        matches!(blocked, Err(SftpError::Status(status)) if status.status_code == StatusCode::PermissionDenied)
    );
    files.remove_dir(subdirectory.to_str().unwrap()).await?;
    assert!(
        matches!(files.read_dir(subdirectory.to_str().unwrap()).await,
        Err(SftpError::Status(status)) if status.status_code == StatusCode::NoSuchFile)
    );

    sftp.close().await?;
    loop {
        match next(&shell).await? {
            Event::Connected => break,
            Event::Data(_) => {}
            _ => anyhow::bail!("The SSH shell closed when SFTP closed"),
        }
    }
    exercise_shell(&shell).await
}

#[cfg(unix)]
async fn connect_openssh(
    dir: &Path,
    session_config: &str,
) -> Result<(Server, terust_ssh::SshConnection)> {
    let identity = dir.join("identity");
    key(&identity, "")?;
    let user = std::env::var("USER")?;
    let (server, port) = start_openssh(dir, &user, session_config).await?;
    Ok((server, connect_openssh_port(&identity, port, user).await?))
}

#[cfg(unix)]
async fn connect_openssh_port(
    identity: &Path,
    port: u16,
    user: String,
) -> Result<terust_ssh::SshConnection> {
    let vault = Vault::open(Path::new(":memory:"))?;
    let client = SshClient::new(tokio::runtime::Handle::current(), Arc::new(vault));
    let target = SshTarget {
        endpoint: Endpoint {
            address: Ipv4Addr::LOCALHOST.to_string(),
            port,
        },
        username: user,
        auth: Authentication::PrivateKey {
            path: identity.display().to_string(),
        },
    };
    let (prompts, backend) = terust_session::channel();
    let (connection, ()) = tokio::time::timeout(Duration::from_secs(5), async {
        tokio::try_join!(client.connect(target, None, &backend.events), async {
            let Event::Prompt(AuthPrompt::Trust(_, reply)) = prompts.events().recv().await? else {
                panic!("Expected first-use host-key confirmation")
            };
            reply.send(TrustDecision::Once).unwrap();
            Ok::<_, anyhow::Error>(())
        })
    })
    .await??;
    Ok(connection)
}

#[cfg(unix)]
#[tokio::test]
async fn sftp_transfers_preserve_destinations_and_remove_cancelled_partials() -> Result<()> {
    use terust_ssh::sftp::transfer::{
        ExistingFile, JobState, Outcome, Progress, Transfer, TransferQueue,
    };
    use tokio::sync::{oneshot, watch};

    let data = tempdir()?;
    let (_server, connection) =
        connect_openssh(data.path(), "Subsystem sftp internal-sftp").await?;
    let sftp = Arc::new(connection.open_sftp().await?);
    let dir = data.path().join("files");
    fs::create_dir(&dir)?;
    let local = dir.join("local.sample");
    let remote = dir.join("远端.sample");
    let downloaded = dir.join("download.sample");
    let fixture: Vec<u8> = (0..(5 * 1024 * 1024))
        .map(|index| (index % 251) as u8)
        .collect();
    fs::write(&local, &fixture)?;
    fs::write(&remote, b"remote file before transfer")?;
    fs::write(&downloaded, b"local file before transfer")?;
    let upload = Transfer::Upload {
        local: local.clone(),
        remote: remote.to_str().unwrap().into(),
    };
    let download = Transfer::Download {
        remote: remote.to_str().unwrap().into(),
        local: downloaded.clone(),
    };

    for (transfer, saved) in [(&upload, &remote), (&download, &downloaded)] {
        let original = fs::read(saved)?;
        let (_alive, stop) = oneshot::channel();
        let (progress, _) = watch::channel(Progress::default());
        let result = transfer
            .run(&sftp, ExistingFile::Keep, stop, progress)
            .await;
        assert!(
            matches!(
                result,
                Outcome::Failed {
                    remote_partial: None,
                    ..
                }
            ),
            "{result:?}"
        );
        assert_eq!(fs::read(saved)?, original);
    }

    let queue = TransferQueue::new(&tokio::runtime::Handle::current());
    for (transfer, destination) in [(&upload, &remote), (&download, &downloaded)] {
        let original = fs::read(destination)?;
        let (cancel, stop) = oneshot::channel();
        let (progress, mut updates) = watch::channel(Progress::default());
        let copy = transfer.run(&sftp, ExistingFile::Replace, stop, progress);
        let stop_after_first_chunk = async {
            while updates.borrow_and_update().bytes == 0 {
                updates.changed().await?;
            }
            cancel.send(()).expect("Transfer still running");
            Ok::<_, anyhow::Error>(())
        };
        let (outcome, stopped) = tokio::join!(copy, stop_after_first_chunk);
        stopped?;
        assert!(matches!(outcome, Outcome::Cancelled), "{outcome:?}");
        assert_eq!(fs::read(destination)?, original);
        assert_eq!(fs::read_dir(&dir)?.count(), 3);
        let job = queue.enqueue(sftp.clone(), transfer.clone(), ExistingFile::Replace)?;
        let mut status = job.state().clone();
        status
            .wait_for(|state| {
                matches!(
                    state,
                    JobState::Completed | JobState::Cancelled | JobState::Failed { .. }
                )
            })
            .await?;
        assert!(
            matches!(*status.borrow(), JobState::Completed),
            "{:?}",
            *status.borrow()
        );
        assert_eq!(job.progress().borrow().bytes, fixture.len() as u64);
        assert_eq!(fs::read_dir(&dir)?.count(), 3);
    }

    let sha256 = |path: &Path| -> Result<Vec<u8>> {
        let output = Command::new("/usr/bin/shasum")
            .args(["-a", "256"])
            .arg(path)
            .output()?;
        ensure!(output.status.success(), "shasum failed");
        Ok(output
            .stdout
            .split(|byte| *byte == b' ')
            .next()
            .unwrap()
            .to_vec())
    };
    assert_eq!(sha256(&local)?, sha256(&remote)?);
    assert_eq!(sha256(&local)?, sha256(&downloaded)?);
    Ok(())
}

#[cfg(unix)]
#[tokio::test]
async fn sftp_failed_upload_can_clean_up_after_reconnecting() -> Result<()> {
    use terust_ssh::sftp::transfer::{
        ExistingFile, JobState, Transfer, TransferQueue, remove_partial,
    };
    use tokio::{io::copy_bidirectional, net, time::timeout};

    let data = tempdir()?;
    let identity = data.path().join("identity");
    key(&identity, "")?;
    let user = std::env::var("USER")?;
    let (_server, port) = start_openssh(data.path(), &user, "Subsystem sftp internal-sftp").await?;
    let relay = net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let relayed_port = relay.local_addr()?.port();
    let relay_task = tokio::spawn(async move {
        let (mut client, _) = relay.accept().await?;
        let mut server = net::TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await?;
        copy_bidirectional(&mut client, &mut server).await
    });
    let connection = connect_openssh_port(&identity, relayed_port, user.clone()).await?;
    let sftp = Arc::new(connection.open_sftp().await?);
    let source = data.path().join("source");
    let destination = data.path().join("destination");
    fs::write(&source, vec![0x44; 16 * 1024 * 1024])?;
    fs::write(&destination, b"complete existing file")?;
    let transfer = Transfer::Upload {
        local: source,
        remote: destination.to_str().unwrap().into(),
    };
    let queue = TransferQueue::new(&tokio::runtime::Handle::current());
    let job = queue.enqueue(sftp, transfer, ExistingFile::Replace)?;
    timeout(Duration::from_secs(15), async {
        job.progress()
            .clone()
            .wait_for(|progress| progress.bytes > 0)
            .await?;
        relay_task.abort();
        let mut state = job.state().clone();
        state
            .wait_for(|state| matches!(state, JobState::Failed { .. }))
            .await?;
        Ok::<_, anyhow::Error>(())
    })
    .await??;
    let JobState::Failed {
        remote_partial: Some(path),
        ..
    } = &*job.state().borrow()
    else {
        panic!("Expected a remote temporary file to be tracked after disconnect");
    };
    assert_eq!(fs::read(destination)?, b"complete existing file");
    let restored = connect_openssh_port(&identity, port, user)
        .await?
        .open_sftp()
        .await?;
    remove_partial(&restored, path).await?;
    assert!(!restored.filesystem().try_exists(path.clone()).await?);
    Ok(())
}

#[cfg(unix)]
#[tokio::test]
async fn remote_and_dynamic_forwards_relay_independently_and_stop() -> Result<()> {
    use terust_ssh::forwarding::ForwardState;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net,
        time::timeout,
    };
    let data = tempdir()?;
    let identity = data.path().join("identity");
    key(&identity, "")?;
    let user = std::env::var("USER")?;
    let (_server, port) = start_openssh(data.path(), &user, "AllowTcpForwarding yes").await?;
    let connection = connect_openssh_port(&identity, port, user).await?;
    timeout(Duration::from_secs(10), async {
        let local = (Ipv4Addr::LOCALHOST, 0);
        let target = net::TcpListener::bind(local).await?;
        let dest = Endpoint {
            address: "127.0.0.1".into(),
            port: target.local_addr()?.port(),
        };
        let bind = net::TcpListener::bind(local).await?.local_addr()?;
        let remote = connection.forward_remote(bind, dest.clone()).await?;
        assert!(connection.forward_remote(bind, dest.clone()).await.is_err());
        let dynamic = connection.forward_dynamic(local.into()).await?;
        let mut reverse = net::TcpStream::connect(bind).await?;
        let (mut receiver, _) = target.accept().await?;
        reverse.write_all(b"ping").await?;
        let mut buf = [0; 4];
        receiver.read_exact(&mut buf).await?;
        assert_eq!(&buf, b"ping");
        receiver.write_all(b"pong").await?;
        reverse.read_exact(&mut buf).await?;
        assert_eq!(&buf, b"pong");
        let mut state = remote.state().clone();
        remote.stop();
        state.wait_for(|s| *s == ForwardState::Stopped).await?;
        assert!(net::TcpStream::connect(bind).await.is_err());
        assert_eq!(receiver.read(&mut buf).await?, 0);
        for mut request in [
            vec![5, 1, 0, 1, 127, 0, 0, 1],
            b"\x05\x01\x00\x03\x09localhost".to_vec(),
        ] {
            let mut socket = net::TcpStream::connect(dynamic.address()).await?;
            socket.write_all(&[5, 1, 0]).await?;
            socket.read_exact(&mut buf[..2]).await?;
            assert_eq!(buf[..2], [5, 0]);
            request.extend(dest.port.to_be_bytes());
            socket.write_all(&request).await?;
            let mut reply = [0; 10];
            socket.read_exact(&mut reply).await?;
            assert_eq!(reply[..2], [5, 0]);
            let (mut receiver, _) = target.accept().await?;
            socket.write_all(b"data").await?;
            receiver.read_exact(&mut buf).await?;
            assert_eq!(&buf, b"data");
            receiver.write_all(b"sent").await?;
            socket.read_exact(&mut buf).await?;
            assert_eq!(&buf, b"sent");
        }
        let mut bad = net::TcpStream::connect(dynamic.address()).await?;
        bad.write_all(&[5, 1, 2]).await?;
        bad.read_exact(&mut buf[..2]).await?;
        assert_eq!(buf[..2], [5, 255]);
        let mut pending = net::TcpStream::connect(dynamic.address()).await?;
        pending.write_all(&[5, 1, 0]).await?;
        pending.read_exact(&mut buf[..2]).await?;
        let mut state = dynamic.state().clone();
        let address = dynamic.address();
        drop(dynamic);
        state.wait_for(|s| *s == ForwardState::Stopped).await?;
        assert_eq!(pending.read(&mut buf).await?, 0);
        net::TcpListener::bind(address).await?;
        let again = connection.forward_remote(bind, dest).await?;
        let mut state = again.state().clone();
        drop(again);
        state.wait_for(|s| *s == ForwardState::Stopped).await?;
        Ok::<_, anyhow::Error>(())
    })
    .await??;
    Ok(())
}

#[cfg(unix)]
#[tokio::test]
async fn ssh_proxy_environment_and_agent_roundtrip() -> Result<()> {
    use terust_model::{ProxyKind, SshProxy};
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::{TcpListener, TcpStream, UnixListener},
    };
    // Set SSH_AUTH_SOCK only in a dedicated test process. Never contact the
    // developer's ssh-agent or mutate the environment of concurrent tests.
    if std::env::var_os("TERUST_TEST_AGENT_CHILD").is_none() {
        let temp = tempdir()?;
        let status = Command::new(std::env::current_exe()?)
            .args([
                "--exact",
                "ssh_proxy_environment_and_agent_roundtrip",
                "--nocapture",
            ])
            .env("TERUST_TEST_AGENT_CHILD", "1")
            .env("SSH_AUTH_SOCK", temp.path().join("agent.sock"))
            .status()?;
        ensure!(status.success(), "isolated agent test failed");
        return Ok(());
    }
    let agent = UnixListener::bind(std::env::var_os("SSH_AUTH_SOCK").unwrap())?;
    let fake = tokio::spawn(async move {
        let (mut sock, _) = agent.accept().await?;
        let mut request = [0; 5];
        sock.read_exact(&mut request).await?;
        assert_eq!(request, [0, 0, 0, 1, 11]);
        sock.write_all(&[0, 0, 0, 5, 12, 0, 0, 0, 0]).await?;
        Ok::<_, anyhow::Error>(())
    });
    let dir = tempdir()?;
    let user = std::env::var("USER")?;
    let identity = dir.path().join("identity");
    key(&identity, "")?;
    // Read the bytes directly from the PTY. An interactive UTF-8 shell's
    // line editor would replace the GBK sequence before od can inspect it.
    let (_server, port) = start_openssh(
        dir.path(),
        &user,
        concat!(
            "AcceptEnv LC_TERUST\nAllowAgentForwarding yes\n",
            "ForceCommand printf 'ENV=%s\\n' \"$LC_TERUST\"; ",
            "printf 'GBK=\\326\\320\\n'; /usr/bin/od -An -tx1 -N 2; /usr/bin/ssh-add -l",
        ),
    )
    .await?;
    let vault = Arc::new(Vault::open(Path::new(":memory:"))?);
    let pin = terust_ssh::server_host_key(&Endpoint {
        address: "127.0.0.1".into(),
        port,
    })
    .await?;
    let endpoint = Endpoint {
        address: "private.invalid".into(),
        port,
    };
    vault.trust(&endpoint, &pin.fingerprint)?;
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let proxy = SshProxy {
        kind: ProxyKind::Http,
        endpoint: Endpoint {
            address: "127.0.0.1".into(),
            port: listener.local_addr()?.port(),
        },
        username: "user".into(),
        password: String::from("pass").into(),
    };
    let relay = tokio::spawn(async move {
        let (mut client, _) = listener.accept().await?;
        let mut request = Vec::new();
        while !request.ends_with(b"\r\n\r\n") {
            request.push(client.read_u8().await?);
        }
        let request = String::from_utf8(request)?;
        assert!(request.starts_with(&format!("CONNECT private.invalid:{port} HTTP/1.1\r\n")));
        assert!(request.contains("Proxy-Authorization: Basic dXNlcjpwYXNz\r\n"));
        let mut ssh = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await?;
        client.write_all(b"HTTP/1.1 200 OK\r\n\r\n").await?;
        tokio::io::copy_bidirectional(&mut client, &mut ssh).await?;
        Ok::<_, anyhow::Error>(())
    });
    let target = SshTarget {
        endpoint,
        username: user,
        auth: Authentication::PrivateKey {
            path: identity.display().to_string(),
        },
    };
    let session = SshClient::new(tokio::runtime::Handle::current(), vault)
        .proxy(Some(proxy))
        .terminal_encoding(Some("GBK".into()))
        .interactive_options(vec![("LC_TERUST".into(), "literal-$(abc)".into())], true)
        .open(target);
    let mut output = Vec::new();
    loop {
        match next(&session).await? {
            Event::Connected => session.send(SessionCommand::Write("中\r".as_bytes().to_vec()))?,
            Event::Data(data) => output.extend(data),
            Event::Finished(reason) => {
                let text = String::from_utf8_lossy(&output);
                ensure!(
                    text.contains("ENV=literal-$(abc)")
                        && text.contains("no identities")
                        && text.contains("GBK=中")
                        && text
                            .lines()
                            .any(|line| line.split_whitespace().eq(["d6", "d0"])),
                    "unexpected {reason:?}: {text}"
                );
                break;
            }
            Event::Prompt(_) => anyhow::bail!("unexpected login prompt"),
            _ => (),
        }
    }
    tokio::time::timeout(Duration::from_secs(3), fake).await???;
    relay.abort();
    Ok(())
}

#[cfg(unix)]
#[tokio::test]
async fn host_chaining_two_gateways_keep_sftp_alive() -> Result<()> {
    let vault = Arc::new(Vault::open(Path::new(":memory:"))?);
    let user = std::env::var("USER")?;
    let mut servers = Vec::new();
    let mut route = Vec::new();
    for config in [
        "AllowTcpForwarding local",
        "AllowTcpForwarding local",
        "Subsystem sftp internal-sftp",
    ] {
        let dir = tempdir()?;
        let identity = dir.path().join("identity");
        key(&identity, "")?;
        let (server, port) = start_openssh(dir.path(), &user, config).await?;
        let endpoint = Endpoint {
            address: "127.0.0.1".into(),
            port,
        };
        let pin = terust_ssh::server_host_key(&endpoint).await?;
        vault.trust(&endpoint, &pin.fingerprint)?;
        route.push(terust_model::SshLogin {
            proxy: None,
            target: SshTarget {
                endpoint,
                username: user.clone(),
                auth: Authentication::PrivateKey {
                    path: identity.display().to_string(),
                },
            },
            password: None,
            keys: None,
        });
        servers.push((server, dir));
    }
    let target = route.pop().unwrap().target;
    let (_session, backend) = terust_session::channel();
    let ssh = SshClient::new(tokio::runtime::Handle::current(), vault).via(route.clone());
    let connection = tokio::time::timeout(
        Duration::from_secs(15),
        ssh.connect(target.clone(), None, &backend.events),
    )
    .await??;
    assert_eq!(connection.identity().endpoint, target.endpoint);
    assert_eq!(connection.identity().jumps.len(), 2);
    for (hop, (endpoint, _, _)) in route.iter().zip(&connection.identity().jumps) {
        assert_eq!(hop.target.endpoint, *endpoint);
    }
    let files = connection.open_sftp().await?;
    drop(connection);
    let dir = servers[2].1.path();
    assert!(
        files
            .filesystem()
            .read_dir(dir.to_str().unwrap())
            .await?
            .any(|entry| entry.file_name() == "sshd.conf")
    );
    files.close().await?;
    Ok(())
}

#[cfg(unix)]
#[tokio::test]
async fn host_chaining_authenticates_each_server_and_never_falls_back() -> Result<()> {
    use auth_server::{AuthServer, GREETING, PASSWORD, USER};
    let destination = AuthServer::start().await?;
    let vault = Arc::new(Vault::open(Path::new(":memory:"))?);
    let ssh = SshClient::new(tokio::runtime::Handle::current(), vault.clone());
    for allow in [false, true] {
        let dir = tempdir()?;
        let key_path = dir.path().join("identity");
        key(&key_path, "")?;
        let user = std::env::var("USER")?;
        let config = if allow {
            "AllowTcpForwarding local"
        } else {
            "AllowTcpForwarding no"
        };
        let (_server, port) = start_openssh(dir.path(), &user, config).await?;
        let key_id = vault.import_private_key("Jump key", &fs::read_to_string(key_path)?)?;
        let mut profile = HostProfile {
            label: "Gateway".into(),
            group: String::new(),
            agent_forwarding: false,
            host_chain: Vec::new(),
            ssh_theme: None,
            backspace: Default::default(),
            telnet: None,
            target: SshTarget {
                endpoint: Endpoint {
                    address: "127.0.0.1".into(),
                    port,
                },
                username: user,
                auth: Authentication::ManagedKey { id: key_id },
            },
        };
        let gateway = vault.save(None, &profile)?;
        let first = profile.target.clone();
        profile.label = "Destination".into();
        profile.host_chain.push(gateway);
        profile.target.endpoint.port = destination.port;
        profile.target.username = USER.into();
        profile.target.auth = Authentication::Password;
        let id = vault.save_with_password(None, &profile, Some(PASSWORD))?;
        let open = || -> Result<Session> {
            let login = vault.login(id)?;
            Ok(ssh
                .for_login(login.credentials.keys)
                .via(login.credentials.jumps)
                .open_with_password(login.host.profile.target, login.credentials.password))
        };
        let session = open()?;
        assert!(
            matches!(next(&session).await?, Event::JumpHost(Some(name)) if name == first.to_string())
        );
        let Event::Prompt(AuthPrompt::Trust(key, reply)) = next(&session).await? else {
            anyhow::bail!("Expected jump host verification")
        };
        assert_eq!(key.endpoint, first.endpoint.to_string());
        reply.send(TrustDecision::Save).unwrap();
        assert!(matches!(next(&session).await?, Event::JumpHost(None)));
        if !allow {
            assert!(
                matches!(next(&session).await?, Event::Finished(ExitReason::Failed(e)) if e.contains("through"))
            );
            assert!(vault.fingerprint(&profile.target.endpoint)?.is_none());
            continue;
        }
        let Event::Prompt(AuthPrompt::Trust(key, reply)) = next(&session).await? else {
            anyhow::bail!("Expected destination verification")
        };
        assert_eq!(key.endpoint, profile.target.endpoint.to_string());
        reply.send(TrustDecision::Save).unwrap();
        assert_shell_greeting(&session, GREETING).await?;
        session
            .send(SessionCommand::Write(b"through the jump".to_vec()))
            .unwrap();
        assert!(
            matches!(next(&session).await?, Event::Data(bytes) if bytes == b"through the jump")
        );
        drop(session);
        let reopened = open()?;
        assert!(matches!(next(&reopened).await?, Event::JumpHost(Some(_))));
        assert!(matches!(next(&reopened).await?, Event::JumpHost(None)));
        assert_shell_greeting(&reopened, GREETING).await?;
    }
    Ok(())
}

#[cfg(unix)]
#[tokio::test]
async fn local_forward_relays_data_releases_ports_and_reports_disconnect() -> Result<()> {
    use terust_ssh::forwarding::ForwardState;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt, copy_bidirectional},
        net,
        time::timeout,
    };

    let data = tempdir()?;
    let identity = data.path().join("identity");
    key(&identity, "")?;
    let user = std::env::var("USER")?;
    let (_server, port) = start_openssh(data.path(), &user, "AllowTcpForwarding local").await?;
    let relay = net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let relayed_port = relay.local_addr()?.port();
    let relay_task = tokio::spawn(async move {
        let (mut client, _) = relay.accept().await?;
        let mut server = net::TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await?;
        copy_bidirectional(&mut client, &mut server).await
    });
    let connection = connect_openssh_port(&identity, relayed_port, user).await?;
    let destination = net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let destination_addr = Endpoint {
        address: Ipv4Addr::LOCALHOST.to_string(),
        port: destination.local_addr()?.port(),
    };
    // The server permits only local forwarding. A rejected remote request
    // must not prevent another channel from using the same transport.
    let denied = connection
        .forward_remote((Ipv4Addr::LOCALHOST, 0).into(), destination_addr.clone())
        .await;
    assert!(denied.is_err());
    let forward = connection
        .forward_local((Ipv4Addr::LOCALHOST, 0).into(), destination_addr.clone())
        .await?;
    let address = forward.address();
    let conflict = connection
        .forward_local(address, destination_addr.clone())
        .await;
    assert!(conflict.is_err());
    assert!(
        connection
            .forward_local((Ipv4Addr::UNSPECIFIED, 0).into(), destination_addr.clone())
            .await
            .is_err()
    );
    let mut socket = net::TcpStream::connect(address).await?;
    timeout(Duration::from_secs(5), async {
        let (mut target, _) = destination.accept().await?;
        socket.write_all(b"SSH local forwarding").await?;
        socket.shutdown().await?;
        let mut received = Vec::new();
        target.read_to_end(&mut received).await?;
        assert_eq!(received, b"SSH local forwarding");
        target.write_all(b"reply after EOF").await?;
        target.shutdown().await?;
        received.clear();
        socket.read_to_end(&mut received).await?;
        assert_eq!(received, b"reply after EOF");
        Ok::<_, anyhow::Error>(())
    })
    .await??;

    let mut stopped = forward.state().clone();
    forward.stop();
    timeout(
        Duration::from_secs(5),
        stopped.wait_for(|state| *state == ForwardState::Stopped),
    )
    .await??;
    let again = connection.forward_local(address, destination_addr).await?;
    let mut disconnected = again.state().clone();
    relay_task.abort();
    timeout(
        Duration::from_secs(5),
        disconnected.wait_for(|state| *state == ForwardState::Disconnected),
    )
    .await??;
    assert!(net::TcpListener::bind(address).await.is_ok());
    Ok(())
}

#[cfg(unix)]
#[tokio::test]
async fn openssh_login_persists_host_trust_and_blocks_changed_keys() -> Result<()> {
    let dir = tempdir()?;
    let dir = dir.path();
    let identity = dir.join("identity");
    key(&identity, "temporary passphrase")?;
    let user = std::env::var("USER")?;
    let (_server, port) = start_openssh(dir, &user, "ForceCommand /bin/sh -i").await?;
    let path = dir.join("vault");
    let vault = Vault::open(&path)?;
    let target = SshTarget {
        endpoint: Endpoint {
            address: "127.0.0.1".into(),
            port,
        },
        username: user,
        auth: Authentication::Password,
    };
    vault.save(
        None,
        &HostProfile {
            label: "Loopback".into(),
            agent_forwarding: false,
            host_chain: Vec::new(),
            ssh_theme: None,
            backspace: Default::default(),
            telnet: None,
            group: "Test".into(),
            target,
        },
    )?;
    let host = Vault::open(&path)?.hosts()?.pop().unwrap();
    let target = host.profile.target.clone();
    let ssh = SshClient::new(tokio::runtime::Handle::current(), Arc::new(vault.clone()));
    let pending = ssh.open(target.clone());
    let Event::Prompt(AuthPrompt::Trust(_, mut answer)) = next(&pending).await? else {
        panic!("Expected host-key prompt")
    };
    drop(pending);
    tokio::time::timeout(Duration::from_secs(3), answer.closed()).await?;
    assert!(vault.fingerprint(&target.endpoint)?.is_none());
    let rejected = ssh.open(target.clone());
    let Event::Prompt(AuthPrompt::Trust(_, reply)) = next(&rejected).await? else {
        panic!("Expected first-use prompt")
    };
    let _ = reply.send(TrustDecision::Reject);
    assert!(matches!(next(&rejected).await?, Event::Finished(_)));
    assert!(Vault::open(&path)?.fingerprint(&target.endpoint)?.is_none());
    // This server only accepts keys. A saved password skips the credential prompt.
    let declined = ssh.open_with_password(
        target.clone(),
        Some(Zeroizing::new("fixture-password".into())),
    );
    let Event::Prompt(AuthPrompt::Trust(details, reply)) = next(&declined).await? else {
        panic!("Expected trust prompt")
    };
    assert!(details.fingerprint.starts_with("SHA256:"));
    let _ = reply.send(TrustDecision::Save);
    let Event::Finished(ExitReason::Failed(message)) = next(&declined).await? else {
        panic!("Expected password authentication to fail")
    };
    assert!(message.contains("Authentication failed"), "{message}");

    let mut profile = host.profile;
    profile.target.auth = Authentication::PrivateKey {
        path: identity.display().to_string(),
    };
    vault.save(Some(host.id), &profile)?;
    let saved = Vault::open(&path)?.hosts()?;
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].id, host.id);
    let target = saved[0].profile.target.clone();
    for first in [true, false] {
        let mut requested = target.clone();
        if !first {
            requested.username.clear();
        }
        let session = if first {
            ssh.open(requested)
        } else {
            ssh.open_with_term(requested, None, "linux")
        };
        if !first {
            let Event::Prompt(AuthPrompt::Username(reply)) = next(&session).await? else {
                panic!("Expected username prompt")
            };
            let _ = reply.send(target.username.clone());
        }
        let Event::Prompt(AuthPrompt::Secret(SecretKind::KeyPassphrase, reply)) =
            next(&session).await?
        else {
            panic!("Expected private key passphrase")
        };
        let _ = reply.send(Zeroizing::new("temporary passphrase".to_owned()));
        loop {
            match next(&session).await? {
                Event::Connected => break,
                Event::Data(_) => {}
                Event::Finished(s) => panic!("{s:?}"),
                _ => panic!("Unexpected authentication prompt"),
            }
        }
        verify_term(&session, if first { "xterm-256color" } else { "linux" }).await?;
        exercise_shell(&session).await?;
    }
    let other = dir.join("previous-vault");
    let other = Vault::open(&other)?;
    other.trust(&target.endpoint, "previously trusted fingerprint")?;
    let changed = SshClient::new(tokio::runtime::Handle::current(), Arc::new(other)).open(target);
    let Event::Prompt(AuthPrompt::Trust(details, reply)) = next(&changed).await? else {
        panic!("Expected verification before authentication")
    };
    assert_eq!(
        details.previous_fingerprint.as_deref(),
        Some("previously trusted fingerprint")
    );
    reply.send(TrustDecision::Reject).unwrap();
    let Event::Finished(ExitReason::Failed(message)) = next(&changed).await? else {
        panic!("Changed host reached authentication")
    };
    assert!(message.contains("Host key changed"), "{message}");
    Ok(())
}
