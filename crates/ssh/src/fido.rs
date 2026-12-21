//! OpenSSH security keys. Only a non-resident credential handle leaves the
//! authenticator. Never add a key to the user's long-lived SSH agent.
use anyhow::{Context, Result, ensure};
use russh::{
    client::{AuthResult, Handle},
    keys::{PrivateKey, ssh_key::Certificate},
};
use std::{path::PathBuf, process::Stdio, time::Duration};
use tokio::process::Command;
use zeroize::Zeroizing;

fn openssh(name: &str) -> Command {
    let program = [
        "/opt/homebrew/opt/openssh/bin",
        "/usr/local/opt/openssh/bin",
        "/usr/bin",
    ]
    .into_iter()
    .map(|dir| PathBuf::from(dir).join(name))
    .find(|p| p.is_file())
    .unwrap_or_else(|| name.into());
    let mut cmd = Command::new(program);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .env("SSH_SK_PROVIDER", "internal")
        .env_remove("SSH_AUTH_SOCK")
        .env("SSH_ASKPASS_REQUIRE", "never")
        .kill_on_drop(true);
    #[cfg(unix)]
    cmd.process_group(0);
    cmd
}

pub async fn enroll_fido() -> Result<Zeroizing<String>> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("identity");
    let mut cmd = openssh("ssh-keygen");
    cmd.args(["-q", "-t", "ecdsa-sk", "-N", "", "-C", "", "-f"])
        .arg(&path);
    let status = tokio::time::timeout(Duration::from_secs(60), cmd.status())
        .await
        .context("FIDO2 registration timed out.")?
        .context("Cannot start OpenSSH ssh-keygen.")?;
    ensure!(
        status.success(),
        "Insert and touch a FIDO2 device. Check that OpenSSH supports FIDO2 and the device permits touch-only enrollment."
    );
    let text = Zeroizing::new(tokio::fs::read_to_string(path).await?);
    ensure!(
        crate::inspect_private_key(&text)?.algorithm == Some("FIDO2"),
        "Expected an OpenSSH security key."
    );
    Ok(text)
}

#[cfg(unix)]
struct IsolatedAgent {
    signer: russh::keys::agent::client::AgentClient<tokio::net::UnixStream>,
    process: tokio::process::Child,
    _dir: tempfile::TempDir,
}

#[cfg(unix)]
async fn load(key: &PrivateKey) -> Result<IsolatedAgent> {
    use russh::keys::agent::client::AgentClient;
    use tokio::io::AsyncWriteExt;
    // A short path also fits the macOS sockaddr_un limit.
    let dir = tempfile::Builder::new()
        .prefix("terust-sk-")
        .tempdir_in("/tmp")?;
    let path = dir.path().join("agent");
    let mut process = openssh("ssh-agent")
        .args(["-D", "-a"])
        .arg(&path)
        .spawn()
        .context("Unable to start an isolated SSH agent for FIDO2.")?;
    let signer = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if let Ok(agent) = AgentClient::connect_uds(&path).await {
                return Ok::<_, anyhow::Error>(agent);
            }
            ensure!(process.try_wait()?.is_none(), "The FIDO2 SSH agent exited.");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .context("FIDO2 SSH agent did not start.")??;
    let mut add = openssh("ssh-add")
        .env("SSH_AUTH_SOCK", &path)
        .arg("-")
        .stdin(Stdio::piped())
        .spawn()
        .context("Unable to start ssh-add for FIDO2.")?;
    let handle = key.to_openssh(Default::default())?;
    add.stdin
        .take()
        .context("ssh-add has no input")?
        .write_all(handle.as_bytes())
        .await?;
    ensure!(
        add.wait().await?.success(),
        "OpenSSH could not load this security key."
    );
    Ok(IsolatedAgent {
        signer,
        process,
        _dir: dir,
    })
}

#[cfg(unix)]
pub(super) async fn authenticate(
    client: &mut Handle<super::auth::Verifier>,
    user: &str,
    key: &PrivateKey,
    cert: Option<Certificate>,
) -> Result<AuthResult> {
    let mut agent = tokio::time::timeout(Duration::from_secs(10), load(key))
        .await
        .context("FIDO2 agent did not load the key in time.")??;
    let result = tokio::time::timeout(Duration::from_secs(60), async {
        match cert {
            Some(cert) => {
                client
                    .authenticate_certificate_with(user, cert, None, &mut agent.signer)
                    .await
            }
            None => {
                client
                    .authenticate_publickey_with(
                        user,
                        key.public_key().clone(),
                        None,
                        &mut agent.signer,
                    )
                    .await
            }
        }
    })
    .await
    .context("FIDO2 timed out. Touch the security key and try again.")?
    .context("Could not sign in. Insert and touch the matching FIDO2 security key.")?;
    let _ = agent.process.kill().await;
    Ok(result)
}

#[cfg(not(unix))]
pub(super) async fn authenticate(
    _: &mut Handle<super::auth::Verifier>,
    _: &str,
    _: &PrivateKey,
    _: Option<Certificate>,
) -> Result<AuthResult> {
    anyhow::bail!("This platform does not support the isolated OpenSSH security key agent.")
}

#[cfg(all(test, unix))]
#[tokio::test]
async fn p2_agent_loads_security_handles_and_isolates_signatures() -> Result<()> {
    use russh::keys::ssh_key::{private, public};
    let public = public::SkEd25519::new(public::Ed25519PublicKey([1; 32]), "ssh:");
    let handle = private::SkEd25519::new(public, 1, vec![7; 32])?;
    let fixture = PrivateKey::new(private::KeypairData::SkEd25519(handle), "fixture")?;
    let mut hardware = load(&fixture).await.context("Loading SK fixture")?;
    assert_eq!(hardware.signer.request_identities().await?.len(), 1);
    // Exercise the same signing socket without asking for a hardware touch.
    let key = PrivateKey::from_openssh(crate::generate_ed25519_key("", 4)?.as_bytes())?;
    let mut software = load(&key).await?;
    let sig = software
        .signer
        .sign_request_signature(key.public_key(), None, b"test")
        .await?;
    assert_eq!(sig.algorithm(), key.algorithm());
    assert!(
        hardware
            .signer
            .sign_request_signature(key.public_key(), None, b"test")
            .await
            .is_err()
    );
    hardware.process.kill().await?;
    software.process.kill().await?;
    Ok(())
}
