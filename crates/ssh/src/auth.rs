use anyhow::{Context, Result, bail, ensure};
use async_channel::{Receiver, Sender};
use russh::{
    MethodKind,
    client::{self, AuthResult, KeyboardInteractiveAuthResponse},
    keys::{
        HashAlg, PrivateKey, PrivateKeyWithHashAlg, PublicKeyOrCertificate, decode_secret_key,
        load_secret_key,
    },
};
use std::{
    path::PathBuf,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};
use terust_model::{Authentication, Endpoint, KnownHost, KnownHosts, PrivateKeys, SshTarget};
use terust_session::{
    AuthChallenge, AuthPrompt, ChallengeField, Event, HostKey, SecretKind, TrustDecision,
};
use tokio::sync::{oneshot, watch};
use zeroize::Zeroizing;

// The probe owns no user credentials or trust store. Accept the key only for
// this exchange and return it after russh has verified the exchange signature.
struct Probe(Arc<OnceLock<(String, String)>>);

impl client::Handler for Probe {
    type Error = anyhow::Error;

    async fn check_server_key(&mut self, server_key: &PublicKeyOrCertificate) -> Result<bool> {
        let key = server_key.public_key();
        Ok(self
            .0
            .set((
                key.algorithm().to_string(),
                key.fingerprint(HashAlg::Sha256).to_string(),
            ))
            .is_ok())
    }
}

/// Complete key exchange only. Never authenticate, open channels or persist trust.
pub async fn server_host_key(endpoint: &Endpoint) -> Result<HostKey> {
    use std::time::Duration;
    let limit = Duration::from_secs(15);
    let config = client::Config {
        preferred: crate::algorithms::PREFERRED,
        inactivity_timeout: Some(limit),
        ..Default::default()
    };
    let observed = Arc::new(OnceLock::new());
    let client = tokio::time::timeout(
        limit,
        client::connect(
            Arc::new(config),
            (endpoint.address.as_str(), endpoint.port),
            Probe(observed.clone()),
        ),
    )
    .await
    .context("SSH host verification timed out.")?
    .context("Could not complete the SSH handshake. Check the address and port.")?;
    let _ = client
        .disconnect(russh::Disconnect::ByApplication, "Host key checked", "en")
        .await;
    let (algorithm, fingerprint) = observed
        .get()
        .context("The SSH server returned no host key.")?;
    Ok(HostKey {
        endpoint: endpoint.to_string(),
        algorithm: algorithm.clone(),
        fingerprint: fingerprint.clone(),
        previous_fingerprint: None,
    })
}

pub(super) struct Verifier {
    agent: watch::Receiver<Option<PathBuf>>,
    pub(super) routes: crate::forwarding::RemoteRoutes,
    pub(super) fingerprint: Arc<OnceLock<String>>,
    pub(super) disconnect: Arc<OnceLock<russh::Disconnect>>,
    endpoint: Endpoint,
    known_hosts: Arc<dyn KnownHosts>,
    events: Sender<Event>,
    cancelled: Receiver<()>,
    timed_out: Arc<AtomicBool>,
    _transport_alive: watch::Sender<()>,
}

impl Verifier {
    pub fn new(
        agent: watch::Receiver<Option<PathBuf>>,
        endpoint: Endpoint,
        known_hosts: Arc<dyn KnownHosts>,
        events: Sender<Event>,
        cancelled: Receiver<()>,
        timed_out: Arc<AtomicBool>,
        transport_alive: watch::Sender<()>,
    ) -> Self {
        Self {
            agent,
            routes: Default::default(),
            fingerprint: Arc::new(OnceLock::new()),
            disconnect: Arc::new(OnceLock::new()),
            endpoint,
            known_hosts,
            events,
            cancelled,
            timed_out,
            _transport_alive: transport_alive,
        }
    }
}

impl client::Handler for Verifier {
    type Error = anyhow::Error;

    async fn server_channel_open_agent_forward(
        &mut self,
        channel: russh::Channel<client::Msg>,
        reply: client::ChannelOpenHandle,
        _: &mut client::Session,
    ) -> Result<()> {
        // Dropping the reply rejects unsolicited channels, including jumps
        // and connections opened by MCP, SFTP and port forwarding.
        let mut lifetime = self.agent.clone();
        let Some(path) = lifetime.borrow_and_update().clone() else {
            return Ok(());
        };
        tokio::spawn(async move {
            let bridge = async move {
                #[cfg(unix)]
                let socket = tokio::net::UnixStream::connect(path).await;
                #[cfg(windows)]
                let socket = tokio::net::windows::named_pipe::ClientOptions::new().open(path);
                let Ok(mut socket) = socket else { return };
                reply.accept().await;
                let mut stream = channel.into_stream();
                let _ = tokio::io::copy_bidirectional(&mut socket, &mut stream).await;
            };
            tokio::select! {
                biased;
                _ = lifetime.changed() => (),
                _ = bridge => (),
            }
        });
        Ok(())
    }

    async fn server_channel_open_forwarded_tcpip(
        &mut self,
        channel: russh::Channel<client::Msg>,
        address: &str,
        port: u32,
        _: &str,
        _: u32,
        reply: client::ChannelOpenHandle,
        _: &mut client::Session,
    ) -> Result<()> {
        self.routes.dispatch(address, port, channel, reply);
        Ok(())
    }

    async fn check_server_key(&mut self, server_key: &PublicKeyOrCertificate) -> Result<bool> {
        let key = server_key.public_key();
        let fingerprint = key.fingerprint(HashAlg::Sha256).to_string();
        let previous = self.known_hosts.fingerprint(&self.endpoint)?;
        if previous.as_deref() == Some(fingerprint.as_str()) {
            let _ = self.fingerprint.set(fingerprint);
            return Ok(true);
        }
        let (answer, reply) = oneshot::channel();
        let details = HostKey {
            endpoint: self.endpoint.to_string(),
            algorithm: key.algorithm().to_string(),
            fingerprint: fingerprint.clone(),
            previous_fingerprint: previous.clone(),
        };
        let decision = tokio::select! {
            biased;
            _ = self.cancelled.recv() => TrustDecision::Reject,
            outcome = async {
                self.events
                    .send(Event::Prompt(AuthPrompt::Trust(details, answer)))
                    .await
                    .context("Session closed")?;
                Ok::<_, anyhow::Error>(reply.await.unwrap_or(TrustDecision::Reject))
            } => outcome?,
        };
        match decision {
            TrustDecision::Reject if previous.is_some() => {
                bail!("Host key changed and was not accepted.")
            }
            TrustDecision::Reject => bail!("Host key was not accepted."),
            TrustDecision::Once => {
                // Another connection can establish a pin while the prompt is open.
                let current = self.known_hosts.fingerprint(&self.endpoint)?;
                ensure!(
                    current == previous || current.as_deref() == Some(fingerprint.as_str()),
                    "Host key changed. Connection blocked."
                );
            }
            TrustDecision::Save => match previous {
                Some(previous) => self.known_hosts.replace_trusted_key(
                    &KnownHost {
                        endpoint: self.endpoint.clone(),
                        fingerprint: previous,
                    },
                    &fingerprint,
                )?,
                None => self.known_hosts.trust(&self.endpoint, &fingerprint)?,
            },
        }
        let _ = self.fingerprint.set(fingerprint);
        Ok(true)
    }

    async fn disconnected(&mut self, reason: client::DisconnectReason<Self::Error>) -> Result<()> {
        match reason {
            client::DisconnectReason::ReceivedDisconnect(info) => {
                // Never copy a server-controlled disconnect message into the user's log.
                let _ = self.disconnect.set(info.reason_code);
                Ok(())
            }
            client::DisconnectReason::Error(error) => {
                if matches!(
                    error.downcast_ref::<russh::Error>(),
                    Some(russh::Error::KeepaliveTimeout)
                ) {
                    self.timed_out.store(true, Ordering::Release);
                }
                Err(error)
            }
        }
    }
}

async fn ask_secret(events: &Sender<Event>, kind: SecretKind) -> Result<Zeroizing<String>> {
    let (answer, reply) = oneshot::channel();
    events
        .send(Event::Prompt(AuthPrompt::Secret(kind, answer)))
        .await
        .context("Session closed")?;
    reply.await.context("Authentication cancelled")
}

async fn keyboard_interactive(
    client: &mut client::Handle<Verifier>,
    user: &str,
    events: &Sender<Event>,
) -> Result<bool> {
    loop {
        let mut response = client
            .authenticate_keyboard_interactive_start(user, None)
            .await?;
        let mut answered = false;
        loop {
            match response {
                KeyboardInteractiveAuthResponse::Success => return Ok(true),
                KeyboardInteractiveAuthResponse::Failure {
                    remaining_methods, ..
                } => {
                    if !answered || !remaining_methods.contains(&MethodKind::KeyboardInteractive) {
                        return Ok(false);
                    }
                    break;
                }
                KeyboardInteractiveAuthResponse::InfoRequest {
                    name,
                    instructions,
                    prompts,
                } => {
                    if prompts.is_empty() {
                        response = client
                            .authenticate_keyboard_interactive_respond(vec![])
                            .await?;
                        continue;
                    }
                    let count = prompts.len();
                    let challenge = AuthChallenge {
                        name,
                        instructions,
                        fields: prompts
                            .into_iter()
                            .map(|p| ChallengeField {
                                label: p.prompt,
                                echo: p.echo,
                            })
                            .collect(),
                    };
                    let (answer, reply) = oneshot::channel();
                    events
                        .send(Event::Prompt(AuthPrompt::Challenge(challenge, answer)))
                        .await
                        .context("Session closed")?;
                    let answers = reply
                        .await
                        .map_err(|_| anyhow::anyhow!("Authentication cancelled"))?;
                    ensure!(answers.len() == count, "Incomplete authentication response");
                    response = client
                        .authenticate_keyboard_interactive_respond(
                            answers
                                .into_iter()
                                .map(|answer| answer.to_string())
                                .collect(),
                        )
                        .await?;
                    answered = true;
                }
            }
        }
    }
}

fn offers(auth: &AuthResult, method: MethodKind) -> bool {
    matches!(auth, AuthResult::Failure { remaining_methods, .. } if remaining_methods.contains(&method))
}

async fn unlock_key(
    load: impl Fn(Option<&str>) -> Result<PrivateKey, russh::keys::Error>,
    events: &Sender<Event>,
) -> Result<PrivateKey> {
    match load(None) {
        Ok(key) => Ok(key),
        Err(russh::keys::Error::KeyIsEncrypted) => {
            let pass = ask_secret(events, SecretKind::KeyPassphrase).await?;
            load(Some(&pass)).context("Unable to unlock private key")
        }
        Err(error) => Err(error).context("Unable to read private key"),
    }
}

async fn private_key(
    authentication: &Authentication,
    private_keys: Option<&dyn PrivateKeys>,
    events: &Sender<Event>,
) -> Result<(PrivateKey, String)> {
    match authentication {
        Authentication::PrivateKey { path } => {
            let path = if let Some(relative) = path.strip_prefix("~/") {
                std::env::home_dir()
                    .context("Home directory unavailable")?
                    .join(relative)
            } else {
                PathBuf::from(path)
            };
            Ok((
                unlock_key(|pass| load_secret_key(&path, pass), events).await?,
                String::new(),
            ))
        }
        Authentication::ManagedKey { id } => {
            let (key, certificate) = private_keys
                .context("The local Keychain is unavailable")?
                .identity(*id)?;
            Ok((
                unlock_key(|pass| decode_secret_key(&key, pass), events).await?,
                certificate,
            ))
        }
        Authentication::Password => bail!("No private key is attached"),
    }
}

pub(super) async fn authenticate(
    client: &mut client::Handle<Verifier>,
    target: &SshTarget,
    password: Option<Zeroizing<String>>,
    events: &Sender<Event>,
    private_keys: Option<&dyn PrivateKeys>,
) -> Result<()> {
    let mut method = "password";
    let auth = match &target.auth {
        Authentication::Password => {
            if let Some(pass) = password {
                client
                    .authenticate_password(&target.username, pass.as_str())
                    .await?
            } else {
                let methods = client.authenticate_none(&target.username).await?;
                if offers(&methods, MethodKind::Password) {
                    let pass = ask_secret(events, SecretKind::Password).await?;
                    client
                        .authenticate_password(&target.username, pass.as_str())
                        .await?
                } else {
                    methods
                }
            }
        }
        key_auth => {
            method = "public key";
            let (key, certificate) = private_key(key_auth, private_keys, events).await?;
            let cert = if certificate.is_empty() {
                None
            } else {
                let cert = crate::keys::user_certificate(&certificate, key.public_key())?;
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)?
                    .as_secs();
                ensure!(
                    now >= cert.valid_after() && now < cert.valid_before(),
                    "SSH certificate is expired or not yet valid."
                );
                Some(cert)
            };
            let hash = client.best_supported_rsa_hash().await?.flatten();
            let result = if key.algorithm().as_str().starts_with("sk-") {
                crate::fido::authenticate(client, &target.username, &key, cert).await?
            } else {
                let signing_key = PrivateKeyWithHashAlg::new(Arc::new(key), hash);
                match cert {
                    Some(cert) => {
                        client
                            .authenticate_openssh_cert(&target.username, signing_key, cert)
                            .await?
                    }
                    None => {
                        client
                            .authenticate_publickey(&target.username, signing_key)
                            .await?
                    }
                }
            };
            if offers(&result, MethodKind::Password)
                && let Some(password) = password
            {
                method = "password";
                client
                    .authenticate_password(&target.username, password.as_str())
                    .await?
            } else {
                result
            }
        }
    };
    if auth.success() {
        return Ok(());
    }
    if offers(&auth, MethodKind::KeyboardInteractive) {
        method = "keyboard-interactive";
        if keyboard_interactive(client, &target.username, events).await? {
            return Ok(());
        }
    }
    // A closed reply channel can also look like a rejection with no remaining methods.
    let hint = if client.is_closed() {
        "The connection closed during login. Check the account's login policy and SSH server logs."
    } else {
        "Check the username and authentication methods allowed by the server."
    };
    bail!(
        "Authentication failed ({method}) for {}.\n{hint}",
        target.username
    )
}
