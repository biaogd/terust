//! Only the Desktop receives reports. Execution and cancellation ownership stay
//! in each MCP session, so closing a window cannot kill a remote job.
use super::Session;
#[cfg(unix)]
use anyhow::Context;
use anyhow::{Result, ensure};
use ring::{
    hmac,
    rand::{SecureRandom, SystemRandom},
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
#[cfg(windows)]
use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeServer, ServerOptions};
#[cfg(unix)]
use tokio::net::{UnixListener, UnixStream};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    runtime::Handle,
    task::JoinHandle,
    time::{sleep, timeout},
};
use zeroize::Zeroizing;

/// Display-only metadata for a pending decision. No command text is duplicated
/// here, and no part of this structure can grant permission to execute.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApprovalDetail {
    pub reason: ApprovalReason,
    pub risks: Vec<RiskSpan>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jev: Option<JevIssue>,
}

/// Only a fixed local explanation may cross IPC. Never display provider text.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum JevIssue {
    LowConfidence,
    Review,
    KeyRejected,
    Timeout,
    Unavailable,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalReason {
    Command,
    EveryCommand,
    SharedSnippet,
    FileChange,
    LocalUpload,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct RiskSpan {
    /// UTF-8 byte offsets in Activity::approval, before escaping for display.
    pub range: std::ops::Range<usize>,
    pub kind: RiskKind,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RiskKind {
    Change,
    Delete,
    Permissions,
    Service,
    Redirect,
    Elevated,
    Script,
    ToolPermission,
    Unverified,
    Syntax,
    Limit,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Activity {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<terust_vault::mcp::TaskContext>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    pub id: u64,
    pub host: i64,
    pub label: String,
    pub operation: String,
    pub status: String,
    pub duration: i64,
    pub approval: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval_detail: Option<ApprovalDetail>,
    /// Older MCP processes report only the overall job duration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval_remaining_ms: Option<u64>,
    pub preview: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Report {
    #[serde(skip)]
    pub http: bool,
    pub client: i64,
    pub label: String,
    pub jobs: Vec<Activity>,
    pub connections: Vec<(i64, String)>,
    pub revision: u64,
}
#[derive(Clone, Serialize, Deserialize)]
pub enum Action {
    Allow(u64),
    Deny(u64),
    Cancel(u64),
    Disconnect(i64),
}
#[derive(Default)]
struct Peer {
    report: Option<Report>,
    actions: Vec<Action>,
}
type Peers = Arc<Mutex<BTreeMap<u64, Peer>>>;
fn next_peer() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// HTTP sessions already run inside Desktop. Share the approval queue without
/// opening another socket, serializing previews or exposing control to HTTP.
#[derive(Clone)]
pub struct LocalControl(Peers);

impl LocalControl {
    pub async fn publish(&self, session: &Session) {
        struct Registration(u64, Peers);
        impl Drop for Registration {
            fn drop(&mut self) {
                self.1.lock().unwrap().remove(&self.0);
            }
        }
        let peer = Registration(next_peer(), self.0.clone());
        session
            .online
            .store(true, std::sync::atomic::Ordering::Release);
        loop {
            let mut report = session.report();
            report.http = true;
            let idle = report.jobs.is_empty();
            let actions = {
                let mut peers = self.0.lock().unwrap();
                let slot = peers.entry(peer.0).or_default();
                slot.report = Some(report);
                std::mem::take(&mut slot.actions)
            };
            for action in actions {
                session.control(action);
            }
            tokio::select! {
                _ = session.closed() => break,
                _ = session.changed.notified() => {}
                _ = sleep(Duration::from_millis(if idle {400}else{100})) => {}
            }
        }
    }
}
pub struct Monitor {
    peers: Peers,
    task: JoinHandle<()>,
    #[cfg(unix)]
    path: PathBuf,
}
impl Drop for Monitor {
    fn drop(&mut self) {
        self.task.abort();
        #[cfg(unix)]
        let _ = std::fs::remove_file(&self.path);
    }
}

#[cfg(unix)]
fn bind(path: &Path) -> Result<UnixListener> {
    use std::os::unix::fs::{FileTypeExt, PermissionsExt};
    if let Ok(meta) = std::fs::symlink_metadata(path) {
        ensure!(meta.file_type().is_socket(), "Invalid MCP control socket");
        let err = std::os::unix::net::UnixStream::connect(path)
            .err()
            .context("Desktop already running")?;
        ensure!(
            err.kind() == std::io::ErrorKind::ConnectionRefused,
            "Control socket unavailable"
        );
        std::fs::remove_file(path)?;
    }
    let listener = UnixListener::bind(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    Ok(listener)
}

#[cfg(unix)]
async fn accept(listener: &mut UnixListener) -> std::io::Result<UnixStream> {
    listener.accept().await.map(|(stream, _)| stream)
}

#[cfg(windows)]
fn pipe(path: &Path, first: bool) -> std::io::Result<NamedPipeServer> {
    terust_platform::windows::user_only(|attrs| {
        // SAFETY: the attributes are borrowed for this synchronous call only.
        unsafe {
            ServerOptions::new()
                .first_pipe_instance(first)
                .reject_remote_clients(true)
                .create_with_security_attributes_raw(path, (&raw mut *attrs).cast())
        }
    })
}

#[cfg(windows)]
async fn accept(listener: &mut (PathBuf, NamedPipeServer)) -> std::io::Result<NamedPipeServer> {
    listener.1.connect().await?;
    // Keep the name reserved while serving this client.
    let next = pipe(&listener.0, false)?;
    Ok(std::mem::replace(&mut listener.1, next))
}

impl Monitor {
    pub fn start(path: PathBuf, key: Zeroizing<String>, runtime: &Handle) -> Result<Self> {
        let _guard = runtime.enter();
        #[cfg(unix)]
        let mut listener = bind(&path)?;
        #[cfg(windows)]
        let mut listener = (path.clone(), pipe(&path, true)?);
        let peers = Peers::default();
        let directory = peers.clone();
        let key = Arc::new(key);
        let task = runtime.spawn(async move {
            let mut clients = tokio::task::JoinSet::new();
            loop {
                tokio::select! {
                    result = accept(&mut listener) => {
                        let Ok(stream) = result else {
                            sleep(Duration::from_millis(100)).await;
                            continue;
                        };
                        if clients.len() >= 64 {
                            continue;
                        }
                        let id = next_peer();
                        let (peers, key) = (directory.clone(), key.clone());
                        clients.spawn(async move {
                            let _ = serve(stream, &key, peers.clone(), id).await;
                            peers.lock().unwrap().remove(&id);
                        });
                    }
                    Some(_) = clients.join_next(), if !clients.is_empty() => {}
                }
            }
        });
        Ok(Self {
            peers,
            task,
            #[cfg(unix)]
            path,
        })
    }
    pub fn local_control(&self) -> LocalControl {
        LocalControl(self.peers.clone())
    }
    pub fn reports(&self) -> Vec<(u64, Report)> {
        self.peers
            .lock()
            .unwrap()
            .iter()
            .filter_map(|(&id, p)| Some((id, p.report.clone()?)))
            .collect()
    }
    pub fn send(&self, id: u64, action: Action) {
        if let Some(peer) = self.peers.lock().unwrap().get_mut(&id) {
            peer.actions.push(action);
        }
    }
}
#[cfg(windows)]
pub fn socket_path(vault: &Path) -> PathBuf {
    let vault = vault.canonicalize().unwrap_or_else(|_| vault.to_owned());
    let hash = ring::digest::digest(&ring::digest::SHA256, vault.as_os_str().as_encoded_bytes());
    let id = u128::from_le_bytes(hash.as_ref()[..16].try_into().unwrap());
    PathBuf::from(format!(r"\\.\pipe\terust-{id:032x}"))
}

#[cfg(unix)]
pub fn socket_path(vault: &Path) -> PathBuf {
    let path = vault.with_file_name("mcp.sock");
    if path.as_os_str().len() < 103 {
        return path;
    }
    let hash = ring::digest::digest(&ring::digest::SHA256, vault.as_os_str().as_encoded_bytes());
    std::env::temp_dir().join(format!(
        "terust-{:x}.sock",
        u64::from_le_bytes(hash.as_ref()[..8].try_into().unwrap())
    ))
}

// Both ends prove possession of a device-only key, independent from the
// bearer token in the agent's config. Never send commands before this step.
async fn handshake(
    io: &mut (impl AsyncRead + AsyncWrite + Unpin),
    key: &str,
    desktop: bool,
) -> Result<()> {
    let key = hmac::Key::new(hmac::HMAC_SHA256, key.as_bytes());
    let mut nonce = [0; 65];
    let (ours, theirs) = if desktop {
        (0..32, 32..64)
    } else {
        (32..64, 0..32)
    };
    SystemRandom::new()
        .fill(&mut nonce[ours.clone()])
        .map_err(|_| anyhow::anyhow!("No entropy"))?;
    io.write_all(&nonce[ours]).await?;
    io.read_exact(&mut nonce[theirs]).await?;
    nonce[64] = desktop as u8;
    io.write_all(hmac::sign(&key, &nonce).as_ref()).await?;
    nonce[64] ^= 1;
    let mut tag = [0; 32];
    io.read_exact(&mut tag).await?;
    hmac::verify(&key, &nonce, &tag).map_err(|_| anyhow::anyhow!("Untrusted peer"))
}
async fn send(io: &mut (impl AsyncWrite + Unpin), data: &impl Serialize) -> Result<()> {
    let bytes = serde_json::to_vec(data)?;
    ensure!(bytes.len() <= 2_097_152, "Report too large");
    io.write_u32(bytes.len() as u32).await?;
    io.write_all(&bytes).await?;
    Ok(())
}
async fn receive<T: DeserializeOwned>(io: &mut (impl AsyncRead + Unpin)) -> Result<T> {
    let size = io.read_u32().await?;
    ensure!(size <= 2_097_152, "Report too large");
    let mut buf = vec![0; size as usize];
    io.read_exact(&mut buf).await?;
    Ok(serde_json::from_slice(&buf)?)
}
const DEADLINE: Duration = Duration::from_secs(4);

#[tokio::test]
async fn control_peer_cannot_change_identity_to_receive_queued_decisions() -> Result<()> {
    let peers = Peers::default();
    let (mut client, server) = tokio::io::duplex(1024);
    let mut report = Report {
        http: false,
        client: 1,
        label: "QA".into(),
        jobs: vec![],
        connections: vec![],
        revision: 0,
    };
    let task = tokio::spawn(serve(server, "key", peers.clone(), 7));
    handshake(&mut client, "key", false).await?;
    send(&mut client, &report).await?;
    assert!(receive::<Vec<Action>>(&mut client).await?.is_empty());
    peers
        .lock()
        .unwrap()
        .get_mut(&7)
        .unwrap()
        .actions
        .push(Action::Allow(42));
    report.client = 2;
    send(&mut client, &report).await?;
    assert!(task.await?.is_err());
    assert!(receive::<Vec<Action>>(&mut client).await.is_err());
    Ok(())
}

#[tokio::test]
async fn control_channel_requires_matching_device_keys() {
    for (other, expected) in [("test", true), ("wrong", false)] {
        let (mut a, mut b) = tokio::io::duplex(128);
        let (server, client) = tokio::join!(
            handshake(&mut a, "test", true),
            handshake(&mut b, other, false)
        );
        assert_eq!(server.is_ok(), expected);
        assert_eq!(client.is_ok(), expected);
    }
}

async fn serve(
    mut io: impl AsyncRead + AsyncWrite + Unpin,
    key: &str,
    peers: Peers,
    id: u64,
) -> Result<()> {
    timeout(DEADLINE, handshake(&mut io, key, true)).await??;
    loop {
        let report: Report = timeout(DEADLINE, receive(&mut io)).await??;
        let actions = {
            let mut peers = peers.lock().unwrap();
            let peer = peers.entry(id).or_default();
            ensure!(
                peer.report
                    .as_ref()
                    .is_none_or(|r| r.client == report.client),
                "MCP control peer changed client"
            );
            peer.report = Some(report);
            std::mem::take(&mut peer.actions)
        };
        timeout(DEADLINE, send(&mut io, &actions)).await??;
    }
}
impl Session {
    pub async fn publish(&self, path: &Path) {
        let Ok(key) = self.vault.mcp_control_key() else {
            return;
        };
        loop {
            tokio::select! {
                biased;
                _ = self.closed() => return,
                _ = self.exchange(path, &key) => {}
            }
            self.online
                .store(false, std::sync::atomic::Ordering::Release);
            sleep(Duration::from_millis(500)).await;
        }
    }
    async fn exchange(&self, path: &Path, key: &str) -> Result<()> {
        #[cfg(unix)]
        let mut io = UnixStream::connect(path).await?;
        #[cfg(windows)]
        let mut io = ClientOptions::new().open(path)?;
        timeout(DEADLINE, handshake(&mut io, key, false)).await??;
        loop {
            let report = self.report();
            let idle = report.jobs.is_empty();
            timeout(DEADLINE, send(&mut io, &report)).await??;
            let actions: Vec<Action> = timeout(DEADLINE, receive(&mut io)).await??;
            self.online
                .store(true, std::sync::atomic::Ordering::Release);
            for action in actions {
                self.control(action);
            }
            tokio::select! {
                _ = self.changed.notified() => {}
                _ = sleep(Duration::from_millis(if idle {400}else{100})) => {}
            }
        }
    }
}
