//! TCP forwarding on authenticated SSH transports. Each listener owns its child streams.
mod socks;

use crate::{SshConnection, auth::Verifier};
use anyhow::{Context, Result, ensure};
use russh::{Channel, client};
use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::Duration,
};
use terust_model::{Endpoint, ForwardTarget};
use tokio::{
    io,
    net::{TcpListener, TcpStream},
    sync::watch,
    task::JoinSet,
    time::timeout,
};

const MAX_STREAMS: usize = 64;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
type Client = Arc<client::Handle<Verifier>>;
type Incoming = (Channel<client::Msg>, client::ChannelOpenHandle);

#[derive(Clone, Default)]
pub(super) struct RemoteRoutes(Arc<Mutex<HashMap<SocketAddr, async_channel::Sender<Incoming>>>>);

impl RemoteRoutes {
    // Never trust an incoming channel to supply the local destination. An
    // unregistered, closed or full route drops the reply handle (SSH rejection).
    pub(super) fn dispatch(
        &self,
        address: &str,
        port: u32,
        channel: Channel<client::Msg>,
        reply: client::ChannelOpenHandle,
    ) {
        let (Ok(ip), Ok(port)) = (address.parse(), u16::try_from(port)) else {
            return;
        };
        let routes = self.0.lock().unwrap();
        let bind = SocketAddr::new(ip, port);
        if let Some(tx) = routes.get(&bind).or_else(|| {
            routes
                .iter()
                .find(|(addr, _)| {
                    addr.ip().is_unspecified()
                        && addr.port() == port
                        && addr.is_ipv4() == bind.is_ipv4()
                })
                .map(|(_, tx)| tx)
        }) {
            let _ = tx.try_send((channel, reply));
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ForwardState {
    Listening {
        last_connection_error: Option<String>,
    },
    Stopped,
    Disconnected,
    Failed(String),
}

pub struct Forward {
    address: SocketAddr,
    stop: async_channel::Sender<()>,
    state: watch::Receiver<ForwardState>,
}

pub type LocalForward = Forward;

enum Listener {
    Local(TcpListener, Option<Endpoint>),
    Remote(async_channel::Receiver<Incoming>, Endpoint),
}

impl Forward {
    pub fn address(&self) -> SocketAddr {
        self.address
    }

    pub fn state(&self) -> &watch::Receiver<ForwardState> {
        &self.state
    }

    pub fn stop(&self) {
        self.stop.close();
    }

    pub(super) async fn listen(
        connection: SshConnection,
        client: Client,
        mut closed: watch::Receiver<()>,
        routes: RemoteRoutes,
        bind: SocketAddr,
        target: ForwardTarget,
    ) -> Result<Self> {
        target.validate()?;
        ensure!(!client.is_closed(), "SSH connection closed");
        let (address, listener) = match target {
            ForwardTarget::Remote(destination) => {
                let (tx, rx) = async_channel::bounded(MAX_STREAMS);
                // Reserve fixed ports before requesting the listener to avoid
                // racing the first channel and to reject duplicates on this transport.
                if bind.port() != 0 {
                    let mut map = routes.0.lock().unwrap();
                    ensure!(!map.contains_key(&bind), "Already forwarding {bind}");
                    map.insert(bind, tx.clone());
                }
                let request = client.tcpip_forward(bind.ip().to_string(), bind.port().into());
                let allocated = match timeout(CONNECT_TIMEOUT, request).await {
                    Ok(Ok(port)) => port,
                    Ok(Err(error)) => {
                        routes.0.lock().unwrap().remove(&bind);
                        return Err(error)
                            .with_context(|| format!("Could not listen on remote address {bind}"));
                    }
                    Err(_) => {
                        if bind.port() != 0 {
                            // Queue cancellation behind the unanswered listen request.
                            let cancel = client
                                .cancel_tcpip_forward(bind.ip().to_string(), bind.port().into());
                            let _ = timeout(CONNECT_TIMEOUT, cancel).await;
                            routes.0.lock().unwrap().remove(&bind);
                        }
                        anyhow::bail!("Timed out opening remote address {bind}");
                    }
                };
                let mut address = bind;
                if bind.port() == 0 {
                    let port = u16::try_from(allocated)?;
                    ensure!(port != 0, "SSH server returned an invalid port");
                    address.set_port(port);
                    let mut map = routes.0.lock().unwrap();
                    ensure!(!map.contains_key(&address), "Already forwarding {address}");
                    map.insert(address, tx);
                }
                (address, Listener::Remote(rx, destination))
            }
            _ => {
                let listener = TcpListener::bind(bind)
                    .await
                    .with_context(|| format!("Could not listen on {bind}"))?;
                (
                    listener.local_addr()?,
                    Listener::Local(listener, target.destination().cloned()),
                )
            }
        };
        let (stop, cancelled) = async_channel::bounded::<()>(1);
        let (status, state) = watch::channel(ForwardState::Listening {
            last_connection_error: None,
        });
        tokio::spawn(async move {
            let mut streams = JoinSet::<Result<()>>::new();
            let mut end = loop {
                tokio::select! {
                    biased;
                    _ = cancelled.recv() => break ForwardState::Stopped,
                    _ = closed.changed() => break ForwardState::Disconnected,
                    Some(result) = streams.join_next(), if !streams.is_empty() => {
                        if let Err(error) = result.context("Forwarding task failed").and_then(|r| r) {
                            status.send_replace(ForwardState::Listening {last_connection_error: Some(format!("{error:#}"))});
                        }
                    }
                    incoming = listener.accept(&client), if streams.len() < MAX_STREAMS => {
                        match incoming {
                            Ok(stream) => { streams.spawn(stream); }
                            Err(error) => break ForwardState::Failed(error.to_string()),
                        }
                    }
                }
            };
            let remote = matches!(listener, Listener::Remote(..));
            drop(listener);
            streams.shutdown().await;
            if remote {
                routes.0.lock().unwrap().remove(&address);
                if !connection.is_closed() {
                    let cancel = client
                        .cancel_tcpip_forward(address.ip().to_string(), address.port().into());
                    match timeout(CONNECT_TIMEOUT, cancel).await {
                        Ok(Ok(())) => {}
                        Ok(Err(e)) => {
                            end = ForwardState::Failed(format!(
                                "Could not stop remote forwarding: {e}"
                            ))
                        }
                        Err(_) => {
                            end =
                                ForwardState::Failed("Stopping remote forwarding timed out".into())
                        }
                    }
                }
            }
            drop(connection);
            status.send_replace(end);
        });
        Ok(Self {
            address,
            stop,
            state,
        })
    }
}

impl Listener {
    async fn accept(
        &self,
        client: &Client,
    ) -> Result<std::pin::Pin<Box<dyn Future<Output = Result<()>> + Send>>> {
        match self {
            Self::Local(listener, destination) => {
                let (socket, origin) = listener.accept().await?;
                Ok(Box::pin(outgoing(
                    socket,
                    client.clone(),
                    destination.clone(),
                    origin,
                )))
            }
            Self::Remote(rx, destination) => {
                let (channel, reply) = rx.recv().await?;
                let endpoint = destination.clone();
                Ok(Box::pin(async move {
                    let mut socket = timeout(
                        CONNECT_TIMEOUT,
                        TcpStream::connect((endpoint.address.as_str(), endpoint.port)),
                    )
                    .await
                    .context("Destination connection timed out")?
                    .with_context(|| format!("Could not connect to {endpoint}"))?;
                    reply.accept().await;
                    io::copy_bidirectional(&mut socket, &mut channel.into_stream()).await?;
                    Ok(())
                }))
            }
        }
    }
}

async fn outgoing(
    mut socket: TcpStream,
    client: Client,
    destination: Option<Endpoint>,
    origin: SocketAddr,
) -> Result<()> {
    let dynamic = destination.is_none();
    let destination = match destination {
        Some(endpoint) => endpoint,
        None => timeout(CONNECT_TIMEOUT, socks::request(&mut socket))
            .await
            .context("SOCKS handshake timed out")??,
    };
    // The transport may outlive this listener. Close a late reply even when
    // shutdown cancels the stream task before the SSH server acknowledges it.
    let (tx, rx) = tokio::sync::oneshot::channel();
    tokio::spawn(async move {
        let opening = client.channel_open_direct_tcpip(
            destination.address,
            destination.port.into(),
            origin.ip().to_string(),
            origin.port().into(),
        );
        let result = timeout(CONNECT_TIMEOUT, opening)
            .await
            .context("SSH channel open timed out")
            .and_then(|r| r.context("Could not open the SSH forwarding channel"));
        if let Err(Ok(channel)) = tx.send(result) {
            let _ = channel.close().await;
        }
    });
    let channel = rx.await?;
    if dynamic {
        socks::reply(&mut socket, if channel.is_ok() { 0 } else { 5 }).await?;
    }
    let mut stream = channel?.into_stream();
    io::copy_bidirectional(&mut socket, &mut stream)
        .await
        .context("Forwarded TCP stream failed")?;
    Ok(())
}
