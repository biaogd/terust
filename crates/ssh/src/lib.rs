//! Authenticated SSH connections and interactive sessions.
mod algorithms;
mod auth;
mod connection;
mod diagnostics;
mod fido;
pub use fido::enroll_fido;
pub mod forwarding;
mod keys;
mod proxy;
pub mod sftp;
mod shell;
mod transport;

use anyhow::{Context, Result};
use async_channel::Sender;
pub use auth::server_host_key;
pub use connection::{ExecEvent, ShellLease, ShellProbe, SshConnection, SshIdentity};
pub use keys::{
    PrivateKeyInfo, generate_ed25519_key, inspect_private_key, openssh_public_key,
    validate_certificate, validate_private_key,
};
use std::sync::Arc;
use terust_model::{KnownHosts, PrivateKeys, SshLogin, SshProxy, SshTarget};
use terust_session::{Event, ExitReason, Session};
use tokio::{runtime::Handle, sync::oneshot};
use zeroize::Zeroizing;

#[derive(Clone, Copy)]
enum Purpose {
    Interactive,
    Shared,
}

#[derive(Clone)]
pub struct SshClient {
    executor: Handle,
    known_hosts: Arc<dyn KnownHosts>,
    private_keys: Option<Arc<dyn PrivateKeys>>,
    jumps: Vec<SshLogin>,
    proxy: Option<SshProxy>,
    shell: shell::Options,
}

impl SshClient {
    pub fn new(executor: Handle, known_hosts: Arc<dyn KnownHosts>) -> Self {
        Self {
            executor,
            known_hosts,
            private_keys: None,
            jumps: Vec::new(),
            proxy: None,
            shell: Default::default(),
        }
    }

    pub fn with_private_keys(mut self, private_keys: Arc<dyn PrivateKeys>) -> Self {
        self.private_keys = Some(private_keys);
        self
    }

    pub fn for_login(&self, keys: Option<Arc<dyn PrivateKeys>>) -> Self {
        Self {
            private_keys: keys,
            jumps: Vec::new(),
            proxy: None,
            shell: Default::default(),
            ..self.clone()
        }
    }

    pub fn proxy(mut self, proxy: Option<SshProxy>) -> Self {
        self.proxy = proxy;
        self
    }

    pub fn interactive_options(
        mut self,
        environment: Vec<(String, String)>,
        agent_forwarding: bool,
    ) -> Self {
        self.shell.environment = environment;
        self.shell.agent_forwarding = agent_forwarding;
        self
    }

    pub fn terminal_encoding(mut self, encoding: Option<String>) -> Self {
        self.shell.encoding = encoding;
        self
    }

    pub fn via(mut self, jumps: Vec<SshLogin>) -> Self {
        self.jumps = jumps;
        self
    }

    pub fn executor(&self) -> &Handle {
        &self.executor
    }

    pub fn open(&self, target: SshTarget) -> Session {
        self.open_with_password(target, None)
    }

    pub fn open_with_password(
        &self,
        target: SshTarget,
        password: Option<Zeroizing<String>>,
    ) -> Session {
        self.open_with_term(target, password, "xterm-256color")
    }

    pub fn open_with_term(
        &self,
        target: SshTarget,
        password: Option<Zeroizing<String>>,
        term: &'static str,
    ) -> Session {
        self.open_interactive(target, password, term).0
    }

    /// A dedicated interactive connection can be checked on network changes
    /// without sending any bytes to the user's shell.
    pub fn open_interactive(
        &self,
        target: SshTarget,
        password: Option<Zeroizing<String>>,
        term: &'static str,
    ) -> (Session, oneshot::Receiver<ShellProbe>) {
        let (session, backend) = terust_session::channel();
        let (probe, receiver) = oneshot::channel();
        let mut client = self.clone();
        self.executor.spawn(async move {
            let result = client
                .dial(target, password, &backend.events, Purpose::Interactive)
                .await;
            let options = std::mem::take(&mut client.shell);
            drop(client);
            match result {
                Ok(connection) => {
                    connection
                        .run_shell(backend, term, Some(probe), options)
                        .await
                }
                Err(error) => {
                    let exit = ExitReason::Failed(format!("{error:#}"));
                    let _ = backend.events.send(Event::Finished(exit)).await;
                }
            }
        });
        (session, receiver)
    }

    /// Authenticate a connection without opening a shell. The consumer must answer
    /// `Event::Prompt` on `events` while this future is pending. Closing the event
    /// receiver or dropping the future cancels the attempt.
    pub async fn connect(
        &self,
        target: SshTarget,
        password: Option<Zeroizing<String>>,
        events: &Sender<Event>,
    ) -> Result<SshConnection> {
        let client = self.clone();
        let events = events.clone();
        let (mut answer, reply) = oneshot::channel();
        self.executor.spawn(async move {
            tokio::select! {
                biased;
                _ = answer.closed() => {}
                result = client.dial(target, password, &events, Purpose::Shared) => {
                    let _ = answer.send(result);
                }
            }
        });
        reply.await.context("SSH executor stopped")?
    }

    async fn dial(
        &self,
        target: SshTarget,
        password: Option<Zeroizing<String>>,
        events: &Sender<Event>,
        purpose: Purpose,
    ) -> Result<SshConnection> {
        let login = SshLogin {
            proxy: self.proxy.clone(),
            target,
            password,
            keys: self.private_keys.clone(),
        };
        tokio::select! {
            biased;
            _ = events.closed() => anyhow::bail!("Session closed"),
            result = SshConnection::establish(self, login, events, purpose) => result,
        }
    }
}
