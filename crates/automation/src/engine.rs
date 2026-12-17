use super::*;
use ring::rand::{SecureRandom, SystemRandom};

#[cfg(test)]
mod tests;

/// A transport session is distinct from a client, a task and an SSH shell.
/// Possession of a session ID alone never authenticates a request.
#[derive(Clone, Copy, Eq, PartialEq, Ord, PartialOrd)]
pub struct SessionId(pub(super) [u8; 16]);

impl SessionId {
    pub(super) fn generate() -> Result<Self> {
        let mut bytes = [0; 16];
        SystemRandom::new()
            .fill(&mut bytes)
            .map_err(|_| anyhow::anyhow!("session_unavailable"))?;
        Ok(Self(bytes))
    }
}

/// Owned by one transport service. Run maintain alongside the service.
/// A session holds no reference back to the service or to another session.
pub struct Engine {
    vault: Vault,
    sessions: Mutex<BTreeMap<SessionId, Arc<Session>>>,
}

impl Engine {
    pub fn new(vault: Vault) -> Self {
        Self {
            vault,
            sessions: Default::default(),
        }
    }

    pub fn open_session(&self, token: &str) -> Result<Arc<Session>> {
        let session = Session::new(self.vault.clone(), token)?;
        let mut sessions = self.sessions.lock().unwrap();
        // Match the maximum number of simultaneous Desktop control peers.
        ensure!(sessions.len() < 64, "server_busy");
        ensure!(!sessions.contains_key(&session.id), "session_unavailable");
        sessions.insert(session.id, session.clone());
        Ok(session)
    }

    /// For transports where each request arrives independently. A stdio
    /// connection instead keeps the handle obtained at initialization.
    pub fn session(&self, token: &str, id: SessionId) -> Result<Arc<Session>> {
        let (client, generation) = self.vault.authenticate_mcp_session(token)?;
        self.sessions
            .lock()
            .unwrap()
            .get(&id)
            .filter(|s| s.client == client && s.generation == generation)
            .cloned()
            .context("session_unavailable")
    }

    pub fn close_session(&self, session: &Arc<Session>) {
        let mut sessions = self.sessions.lock().unwrap();
        if sessions
            .get(&session.id)
            .is_some_and(|s| Arc::ptr_eq(s, session))
        {
            sessions.remove(&session.id);
            session.shutdown();
        }
    }

    pub async fn maintain(&self) {
        let mut revision = None;
        let mut cache = BTreeMap::new();
        loop {
            sleep(Duration::from_millis(500)).await;
            let Ok(current) = self.vault.access_revision() else {
                self.shutdown();
                return;
            };
            if revision != Some(current) {
                cache.clear();
                revision = Some(current);
            }
            let sessions: Vec<_> = self.sessions.lock().unwrap().values().cloned().collect();
            let mut live = BTreeSet::new();
            for session in sessions {
                let key = (session.client.id, session.generation);
                let grants = cache.entry(key).or_insert_with(|| {
                    self.vault
                        .mcp_session_grants(&session.client, session.generation)
                });
                if let Ok(grants) = grants {
                    live.insert(key);
                    session.prune(grants);
                } else {
                    self.close_session(&session);
                }
            }
            cache.retain(|key, _| live.contains(key));
        }
    }

    fn shutdown(&self) {
        for session in std::mem::take(&mut *self.sessions.lock().unwrap()).into_values() {
            session.shutdown();
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.shutdown();
    }
}
