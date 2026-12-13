//! Only the Desktop receives reports. Execution and cancellation ownership stay
//! in each stdio process, so closing a window cannot kill a remote job.
use super::Engine;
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
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{UnixListener, UnixStream},
    runtime::Handle,
    task::JoinHandle,
    time::{sleep, timeout},
};
use zeroize::Zeroizing;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Activity {
    pub id: u64,
    pub host: i64,
    pub label: String,
    pub operation: String,
    pub status: String,
    pub duration: i64,
    pub approval: Option<String>,
    pub preview: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Report {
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
pub struct Monitor {
    peers: Peers,
    task: JoinHandle<()>,
    path: PathBuf,
}
impl Drop for Monitor {
    fn drop(&mut self) {
        self.task.abort();
        let _ = std::fs::remove_file(&self.path);
    }
}

impl Monitor {
    pub fn start(path: PathBuf, key: Zeroizing<String>, runtime: &Handle) -> Result<Self> {
        use std::os::unix::fs::{FileTypeExt, PermissionsExt};
        if let Ok(meta) = std::fs::symlink_metadata(&path) {
            ensure!(meta.file_type().is_socket(), "Invalid MCP control socket");
            let err = std::os::unix::net::UnixStream::connect(&path)
                .err()
                .context("Desktop already running")?;
            ensure!(
                err.kind() == std::io::ErrorKind::ConnectionRefused,
                "Control socket unavailable"
            );
            std::fs::remove_file(&path)?;
        }
        let _guard = runtime.enter();
        let listener = UnixListener::bind(&path)?;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
        let peers = Peers::default();
        let directory = peers.clone();
        let key = Arc::new(key);
        let task = runtime.spawn(async move {
            let mut clients = tokio::task::JoinSet::new();
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
            loop {
                tokio::select! {
                    Ok((stream,_))=listener.accept()=>{
                        if clients.len()>=64{continue;}
                    let sequence=NEXT.fetch_add(1,std::sync::atomic::Ordering::Relaxed);
                        let (peers,key,id)=(directory.clone(),key.clone(),sequence);
                        clients.spawn(async move{
                            let _=serve(stream,&key,peers.clone(),id).await;
                            peers.lock().unwrap().remove(&id);
                        });
                    }
                    Some(_)=clients.join_next(),if !clients.is_empty()=>{}
                }
            }
        });
        Ok(Self { peers, task, path })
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
use anyhow::Context;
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
async fn handshake(io: &mut UnixStream, key: &str, desktop: bool) -> Result<()> {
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
async fn send(io: &mut UnixStream, data: &impl Serialize) -> Result<()> {
    let bytes = serde_json::to_vec(data)?;
    ensure!(bytes.len() <= 2_097_152, "Report too large");
    io.write_u32(bytes.len() as u32).await?;
    io.write_all(&bytes).await?;
    Ok(())
}
async fn receive<T: DeserializeOwned>(io: &mut UnixStream) -> Result<T> {
    let size = io.read_u32().await?;
    ensure!(size <= 2_097_152, "Report too large");
    let mut buf = vec![0; size as usize];
    io.read_exact(&mut buf).await?;
    Ok(serde_json::from_slice(&buf)?)
}
const DEADLINE: Duration = Duration::from_secs(4);
async fn serve(mut io: UnixStream, key: &str, peers: Peers, id: u64) -> Result<()> {
    timeout(DEADLINE, handshake(&mut io, key, true)).await??;
    loop {
        let report = timeout(DEADLINE, receive(&mut io)).await??;
        let actions = {
            let mut peers = peers.lock().unwrap();
            let peer = peers.entry(id).or_default();
            peer.report = Some(report);
            std::mem::take(&mut peer.actions)
        };
        timeout(DEADLINE, send(&mut io, &actions)).await??;
    }
}
impl Engine {
    pub async fn publish(&self, path: &Path) {
        let Ok(key) = self.vault.mcp_control_key() else {
            return;
        };
        loop {
            let _ = self.exchange(path, &key).await;
            self.online
                .store(false, std::sync::atomic::Ordering::Release);
            sleep(Duration::from_millis(500)).await;
        }
    }
    async fn exchange(&self, path: &Path, key: &str) -> Result<()> {
        let mut io = UnixStream::connect(path).await?;
        timeout(DEADLINE, handshake(&mut io, key, false)).await??;
        loop {
            timeout(DEADLINE, send(&mut io, &self.report())).await??;
            let actions: Vec<Action> = timeout(DEADLINE, receive(&mut io)).await??;
            self.online
                .store(true, std::sync::atomic::Ordering::Release);
            for action in actions {
                self.control(action);
            }
            sleep(Duration::from_millis(400)).await;
        }
    }
}
