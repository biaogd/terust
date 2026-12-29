use super::{Purpose, SshClient, auth, diagnostics, shell};
use anyhow::{Context, Result};
use async_channel::Sender;
use russh::{Disconnect, client};
use std::{
    net::SocketAddr,
    sync::{
        Arc, Weak,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use terust_model::{Endpoint, ForwardTarget, SshLogin, validate_local_forward};
use terust_session::{AuthPrompt, Backend, Event, ExitReason, Session};
use tokio::{
    runtime::Handle,
    sync::{oneshot, watch},
};

trait Stream: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send {}
impl<T: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send> Stream for T {}

use super::{
    forwarding::{Forward, LocalForward, RemoteRoutes},
    sftp::SftpConnection,
};

/// Progress of a non-PTY SSH command. Dispatching is the last point before
/// sending the request, not confirmation that the server started a process.
pub enum ExecEvent<'a> {
    Dispatching,
    Rejected,
    ExitStatus(u32),
    Output { stderr: bool, data: &'a [u8] },
}

/// An authenticated transport. Each shell owns a connection reference for its
/// lifetime. Dropping the last reference initiates transport shutdown.
#[derive(Clone)]
pub struct SshConnection {
    transport: Arc<Transport>,
}

struct Transport {
    agent: watch::Sender<Option<std::path::PathBuf>>,
    // Keep the direct-tcpip channel's parent alive until its last consumer exits.
    _parent: Option<SshConnection>,
    peer: SocketAddr,
    routes: RemoteRoutes,
    executor: Handle,
    client: Arc<client::Handle<auth::Verifier>>,
    timed_out: Arc<AtomicBool>,
    closed: watch::Receiver<()>,
    identity: SshIdentity,
}

/// Keeps neither the login credentials nor the connection alive.
pub struct ShellProbe {
    pub peer: SocketAddr,
    pub lease: ShellLease,
    client: Weak<client::Handle<auth::Verifier>>,
    expire: oneshot::Sender<()>,
}

/// Bound to one interactive shell, never to a mutable tab or a saved host.
/// Revoked when that shell ends, even if a sibling channel still owns the transport.
#[derive(Clone)]
pub struct ShellLease {
    transport: Weak<Transport>,
    end: watch::Receiver<()>,
}

impl ShellLease {
    pub fn connection(&self) -> Option<SshConnection> {
        let connection = SshConnection {
            transport: self.transport.upgrade()?,
        };
        (self.end.has_changed().is_ok() && !connection.is_closed()).then_some(connection)
    }

    pub async fn closed(&self) {
        let _ = self.end.clone().changed().await;
    }
}

impl ShellProbe {
    pub async fn ping(&self) -> bool {
        let Some(client) = self.client.upgrade() else {
            return false;
        };
        client.send_ping().await.is_ok() && !client.is_closed()
    }

    pub fn expire(self) {
        let _ = self.expire.send(());
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SshIdentity {
    pub proxies: Vec<Option<(terust_model::ProxyKind, Endpoint)>>,
    pub jumps: Vec<(Endpoint, String, String)>,
    pub endpoint: Endpoint,
    pub username: String,
    pub fingerprint: String,
}

impl Drop for Transport {
    fn drop(&mut self) {
        let client = self.client.clone();
        self.executor.spawn(async move {
            let _ = client
                .disconnect(Disconnect::ByApplication, "Closing session", "en")
                .await;
        });
    }
}

impl SshConnection {
    pub(super) async fn establish(
        ssh: &SshClient,
        login: SshLogin,
        events: &Sender<Event>,
        purpose: Purpose,
    ) -> Result<Self> {
        let mut parent = None;
        for jump in &ssh.jumps {
            events
                .send(Event::JumpHost(Some(jump.target.to_string())))
                .await?;
            let connection = Self::authenticate(ssh, parent, jump.clone(), events, purpose)
                .await
                .with_context(|| format!("Could not connect to jump host {}", jump.target))?;
            parent = Some(connection);
        }
        if parent.is_some() {
            events.send(Event::JumpHost(None)).await?;
        }
        Self::authenticate(ssh, parent, login, events, purpose).await
    }

    async fn authenticate(
        ssh: &SshClient,
        parent: Option<Self>,
        login: SshLogin,
        events: &Sender<Event>,
        purpose: Purpose,
    ) -> Result<Self> {
        let SshLogin {
            proxy,
            mut target,
            password,
            keys,
        } = login;
        if target.username.is_empty() {
            let (answer, reply) = oneshot::channel();
            events
                .send(Event::Prompt(AuthPrompt::Username(answer)))
                .await
                .context("Session closed")?;
            target.username = reply.await.context("Username entry cancelled")?;
        }
        target.validate()?;
        let keepalive = match purpose {
            Purpose::Interactive => Duration::from_secs(5),
            Purpose::Shared => Duration::from_secs(30),
        };
        let config = client::Config {
            preferred: crate::algorithms::PREFERRED,
            keepalive_interval: Some(keepalive),
            keepalive_max: 3,
            ..Default::default()
        };
        let limit = Duration::from_secs(15);
        if let Some(proxy) = &proxy {
            proxy.validate()?;
        }
        let endpoint = proxy.as_ref().map_or(&target.endpoint, |p| &p.endpoint);
        let mut proxies = parent
            .as_ref()
            .map(|p| p.identity().proxies.clone())
            .unwrap_or_default();
        proxies.push(proxy.as_ref().map(|p| (p.kind, p.endpoint.clone())));
        let mut jumps = Vec::new();
        let (mut socket, peer, timed_out): (Box<dyn Stream>, _, _) = if let Some(via) = &parent {
            let hop = via.identity();
            jumps.clone_from(&hop.jumps);
            jumps.push((
                hop.endpoint.clone(),
                hop.username.clone(),
                hop.fingerprint.clone(),
            ));
            // Send private DNS names to the jump server without a local lookup.
            let opening = via.transport.client.channel_open_direct_tcpip(
                endpoint.address.clone(),
                endpoint.port.into(),
                "127.0.0.1",
                0,
            );
            let channel = tokio::time::timeout(limit, opening)
                .await
                .with_context(|| format!(
                    "SSH forwarding from {} to {endpoint} timed out after {}s.\nCheck the route from the jump host",
                    hop.endpoint, limit.as_secs()
                ))?
                .with_context(|| format!(
                    "Could not reach {endpoint} through {}.\nCheck forwarding permissions and connectivity from the jump host",
                    hop.endpoint
                ))?;
            (
                Box::new(channel.into_stream()),
                via.transport.peer,
                via.transport.timed_out.clone(),
            )
        } else {
            let socket = diagnostics::connect(endpoint, proxy.is_some(), limit).await?;
            let peer = socket.peer_addr()?;
            (Box::new(socket), peer, Arc::new(AtomicBool::new(false)))
        };
        if let Some(proxy) = proxy {
            tokio::time::timeout(
                limit,
                super::proxy::tunnel(&mut socket, &proxy, &target.endpoint),
            )
            .await
            .with_context(|| format!(
                "Proxy handshake with {} timed out after {}s", proxy.endpoint, limit.as_secs()
            ))?
            .with_context(|| format!(
                "Cannot open SSH proxy tunnel through {}.\nCheck the proxy settings and destination access",
                proxy.endpoint
            ))?;
        }
        // Dropping the dial future also wakes the host-key check running in russh's task.
        let (_handshake, cancelled) = async_channel::bounded::<()>(1);
        let (transport_alive, closed) = watch::channel(());
        let (agent, agent_rx) = watch::channel(None);
        let verifier = auth::Verifier::new(
            agent_rx,
            target.endpoint.clone(),
            ssh.known_hosts.clone(),
            events.clone(),
            cancelled,
            timed_out.clone(),
            transport_alive,
        );
        let fingerprint = verifier.fingerprint.clone();
        let disconnect = verifier.disconnect.clone();
        let routes = verifier.routes.clone();
        let mut socket = super::transport::ReadAhead::new(socket, config.window_size);
        if matches!(purpose, Purpose::Interactive) {
            socket.limit_stalled_writes(keepalive * 4, timed_out.clone());
        }
        let started = tokio::time::Instant::now();
        let mut client = client::connect_stream(Arc::new(config), socket, verifier)
            .await
            .map_err(|error| diagnostics::handshake(error, disconnect.get(), started.elapsed()))?;
        auth::authenticate(&mut client, &target, password, events, keys.as_deref())
            .await
            .map_err(|error| diagnostics::authentication(error, disconnect.get()))?;
        let fingerprint = fingerprint
            .get()
            .context("SSH host key was not verified")?
            .clone();
        Ok(Self {
            transport: Arc::new(Transport {
                agent,
                peer,
                routes,
                executor: ssh.executor.clone(),
                _parent: parent,
                client: Arc::new(client),
                timed_out,
                closed,
                identity: SshIdentity {
                    proxies,
                    jumps,
                    endpoint: target.endpoint,
                    username: target.username,
                    fingerprint,
                },
            }),
        })
    }

    pub fn identity(&self) -> &SshIdentity {
        &self.transport.identity
    }

    /// A UDP client must use the authenticated TCP peer, never a DNS
    /// re-resolution, proxy address, jump host or server-supplied address.
    pub fn direct_peer(&self) -> Option<SocketAddr> {
        let identity = self.identity();
        (identity.jumps.is_empty() && identity.proxies.iter().all(Option::is_none))
            .then_some(self.transport.peer)
    }

    pub fn is_closed(&self) -> bool {
        self.transport.closed.has_changed().is_err()
    }

    /// Run without a PTY. Dropping this future closes only this channel, even
    /// when another exec or file subsystem shares the same SSH transport.
    pub async fn exec(
        &self,
        command: String,
        mut output: impl FnMut(bool, &[u8]) + Send + 'static,
    ) -> Result<u32> {
        self.exec_with_events(command, move |event| {
            if let ExecEvent::Output { stderr, data } = event {
                output(stderr, data);
            }
            Ok(())
        })
        .await
    }

    /// A caller can veto dispatch before the request is sent. Report the exit
    /// status immediately, while still draining remaining data up to close.
    pub async fn exec_with_events(
        &self,
        command: String,
        mut notify: impl FnMut(ExecEvent<'_>) -> Result<()> + Send + 'static,
    ) -> Result<u32> {
        let (mut answer, reply) = oneshot::channel();
        let connection = self.clone();
        self.transport.executor.spawn(async move {
            let client = connection.transport.client.clone();
            let mut opening = std::pin::pin!(client.channel_open_session());
            let opened = tokio::select! {
                biased;
                result=&mut opening=>result,
                _=answer.closed()=>{
                    drop(connection);
                    if let Ok(channel)=opening.await{let _=channel.close().await;}
                    return;
                }
            };
            let mut channel = match opened {
                Ok(channel) => channel,
                Err(e) => {
                    let _ = answer.send(Err(e.into()));
                    return;
                }
            };
            let dispatch = notify(ExecEvent::Dispatching);
            let exchange = async {
                dispatch?;
                channel.exec(true, command.into_bytes()).await?;
                channel.eof().await?;
                let mut code = None;
                let mut accepted = false;
                use russh::ChannelMsg;
                while let Some(msg) = channel.wait().await {
                    match msg {
                        ChannelMsg::Success => accepted = true,
                        ChannelMsg::Data { data } => {
                            accepted = true;
                            notify(ExecEvent::Output {
                                stderr: false,
                                data: &data,
                            })?;
                        }
                        ChannelMsg::ExtendedData { data, .. } => {
                            accepted = true;
                            notify(ExecEvent::Output {
                                stderr: true,
                                data: &data,
                            })?;
                        }
                        ChannelMsg::ExitStatus { exit_status } if code.is_none() => {
                            accepted = true;
                            code = Some(exit_status);
                            notify(ExecEvent::ExitStatus(exit_status))?;
                        }
                        ChannelMsg::Close => break,
                        ChannelMsg::Failure if !accepted => {
                            notify(ExecEvent::Rejected)?;
                            anyhow::bail!("SSH exec request rejected");
                        }
                        _ => {}
                    }
                }
                code.context("SSH channel closed without exit status")
            };
            let result = tokio::select! {
                biased;
                _=answer.closed()=>None,
                result=exchange=>Some(result),
            };
            if let Some(result) = result {
                let _ = answer.send(result);
            }
            let _ = channel.close().await;
        });
        reply.await.context("SSH executor stopped")?
    }

    /// Open a separate shell channel on this connection without reauthenticating.
    pub fn open_shell(&self) -> Session {
        self.open_interactive_channel("xterm-256color", Default::default())
    }

    /// Request a new PTY and run one command instead of starting a login shell.
    pub fn open_terminal(&self, term: &'static str, command: String) -> Session {
        self.open_interactive_channel(
            term,
            shell::Options {
                command: Some(command),
                ..Default::default()
            },
        )
    }

    fn open_interactive_channel(&self, term: &'static str, options: shell::Options) -> Session {
        let (session, backend) = terust_session::channel();
        self.transport
            .executor
            .spawn(self.clone().run_shell(backend, term, None, options));
        session
    }

    /// Start a loopback listener that uses this authenticated SSH transport.
    pub async fn forward_local(
        &self,
        bind: SocketAddr,
        destination: Endpoint,
    ) -> Result<LocalForward> {
        validate_local_forward(bind, &destination)?;
        self.forward(bind, ForwardTarget::Local(destination)).await
    }

    pub async fn forward_remote(&self, bind: SocketAddr, destination: Endpoint) -> Result<Forward> {
        self.forward(bind, ForwardTarget::Remote(destination)).await
    }

    pub async fn forward_dynamic(&self, bind: SocketAddr) -> Result<Forward> {
        self.forward(bind, ForwardTarget::Dynamic).await
    }

    pub async fn forward(&self, bind: SocketAddr, target: ForwardTarget) -> Result<Forward> {
        let connection = self.clone();
        self.transport
            .executor
            .spawn(Forward::listen(
                connection,
                self.transport.client.clone(),
                self.transport.closed.clone(),
                self.transport.routes.clone(),
                bind,
                target,
            ))
            .await
            .context("SSH executor stopped")?
    }

    pub(super) async fn open_sftp_with<T, F, Fut>(&self, init: F) -> Result<SftpConnection<T>>
    where
        T: Send + 'static,
        F: FnOnce(russh::Channel<client::Msg>) -> Fut + Send + 'static,
        Fut: Future<Output = Result<T>> + Send + 'static,
    {
        let connection = self.clone();
        let (mut answer, reply) = oneshot::channel();
        self.transport.executor.spawn(async move {
            if answer.is_closed() {
                return;
            }
            let client = connection.transport.client.clone();
            let mut opening = std::pin::pin!(client.channel_open_session());
            let channel = tokio::select! {
                biased;
                result = &mut opening => result,
                _ = answer.closed() => {
                    drop(connection);
                    if let Ok(channel) = opening.await {
                        let _ = channel.close().await;
                    }
                    return;
                }
            };
            let result = match channel {
                Ok(channel) => SftpConnection::start(connection, channel, &mut answer, init).await,
                Err(error) => Err(error).context("Could not open the SFTP channel"),
            };
            let _ = answer.send(result);
        });
        reply.await.context("SSH executor stopped")?
    }

    pub(super) async fn run_shell(
        self,
        backend: Backend,
        term: &'static str,
        probe: Option<oneshot::Sender<ShellProbe>>,
        options: shell::Options,
    ) {
        if backend.events.is_closed() {
            return;
        }
        // Keep the pending channel request alive until it can be closed, even if
        // its view closes before confirmation. Other channels may still be using SSH.
        let client = self.transport.client.clone();
        let mut opening = std::pin::pin!(client.channel_open_session());
        let channel = tokio::select! {
            biased;
            result = &mut opening => result,
            _ = backend.events.closed() => {
                drop(self);
                if let Ok(channel) = opening.await {
                    let _ = channel.close().await;
                }
                return;
            }
        };
        let result = match channel {
            Ok(channel) => {
                let (expire, expired) = oneshot::channel();
                let (_lifetime, end) = watch::channel(());
                if let Some(tx) = probe {
                    let _ = tx.send(ShellProbe {
                        peer: self.transport.peer,
                        lease: ShellLease {
                            transport: Arc::downgrade(&self.transport),
                            end,
                        },
                        client: Arc::downgrade(&client),
                        expire,
                    });
                }
                tokio::select! {
                    biased;
                    result = shell::run(channel, &backend, term, options, &self.transport.agent) => result,
                    Ok(()) = expired => Ok(ExitReason::TimedOut),
                }
            }
            Err(error) => Ok(ExitReason::Failed(format!(
                "SSH login succeeded, but the session channel could not open.\nCheck the server's session limit and access policy.\nDetail: {error}"
            ))),
        };
        let exit = if self.transport.timed_out.load(Ordering::Acquire)
            && !matches!(result, Ok(ExitReason::Exited(_)))
        {
            ExitReason::TimedOut
        } else if result.is_err() && client.is_closed() {
            ExitReason::Disconnected
        } else {
            result.unwrap_or_else(|err| ExitReason::Failed(format!("{err:#}")))
        };
        let _ = backend.events.send(Event::Finished(exit)).await;
    }
}
