use super::*;
use std::time::Duration;
use terust_model::{Endpoint, KnownHost, KnownHosts};
use terust_ssh::{SshClient, sftp::retryable_connection_error};
use terust_vault::Vault;
use tokio::{
    sync::watch,
    time::{sleep_until, timeout},
};

#[cfg(all(test, any(target_os = "macos", target_os = "linux")))]
mod tests;

// Check both the original pin and current trust before authentication, even
// if the vault changes while the TCP connection is being established.
struct TransferPin(Vault, SshIdentity);

impl KnownHosts for TransferPin {
    fn fingerprint(&self, endpoint: &Endpoint) -> Result<Option<String>> {
        let current = self.0.fingerprint(endpoint)?;
        let expected = if *endpoint == self.1.endpoint {
            &self.1.fingerprint
        } else {
            &self
                .1
                .jumps
                .iter()
                .find(|(ep, _, _)| ep == endpoint)
                .context("Unknown jump host")?
                .2
        };
        ensure!(current.as_ref() == Some(expected), "SSH host trust changed");
        Ok(current)
    }

    fn trust(&self, _: &Endpoint, _: &str) -> Result<()> {
        anyhow::bail!("Reconnect interactively to trust a host")
    }

    fn replace_trusted_key(&self, _: &KnownHost, _: &str) -> Result<()> {
        anyhow::bail!("Cannot change host trust during file transfer")
    }
}

async fn connect(vault: &Vault, endpoint: &RemoteEndpoint) -> Result<Arc<SftpConnection>> {
    let login = vault.login(endpoint.host)?;
    let target = login.host.profile.target;
    ensure!(
        target.endpoint == endpoint.identity.endpoint
            && target.username == endpoint.identity.username,
        "SSH endpoint or username changed"
    );
    let pin = TransferPin(vault.clone(), endpoint.identity.clone());
    let jumps = login.credentials.jumps;
    let proxies = jumps
        .iter()
        .map(|j| j.proxy.as_ref())
        .chain([login.credentials.options.proxy.as_ref()])
        .map(|p| p.map(|p| (p.kind, p.endpoint.clone())));
    ensure!(
        proxies.eq(endpoint.identity.proxies.iter().cloned()),
        "SSH proxy route changed"
    );
    ensure!(
        jumps.len() == endpoint.identity.jumps.len(),
        "SSH route changed"
    );
    for (jump, (ep, user, _)) in jumps.iter().zip(&endpoint.identity.jumps) {
        ensure!(
            jump.target.endpoint == *ep && jump.target.username == *user,
            "SSH route changed"
        );
        pin.fingerprint(ep)?;
    }
    pin.fingerprint(&target.endpoint)?;
    let ssh = SshClient::new(tokio::runtime::Handle::current(), Arc::new(pin))
        .for_login(login.credentials.keys)
        .proxy(login.credentials.options.proxy)
        .via(jumps);
    let (session, backend) = terust_session::channel();
    let connection = tokio::select! {
        result = ssh.connect(target, login.credentials.password, &backend.events) => result?,
        _ = async {
            while let Ok(terust_session::Event::JumpHost(_)) = session.events().recv().await {}
        } => anyhow::bail!("Interactive login required"),
    };
    ensure!(
        connection.identity() == &endpoint.identity,
        "SSH identity changed"
    );
    Ok(Arc::new(connection.open_sftp().await?))
}

async fn backoff(delay: u64, countdown: &watch::Sender<u64>) {
    let start = tokio::time::Instant::now();
    for elapsed in 0..delay {
        countdown.send_replace(delay - elapsed);
        sleep_until(start + Duration::from_secs(elapsed + 1)).await;
    }
    countdown.send_replace(0);
}

async fn reconnect(
    vault: Vault,
    endpoint: RemoteEndpoint,
    countdown: watch::Sender<u64>,
) -> Result<Arc<SftpConnection>> {
    let mut delay = 1;
    loop {
        backoff(delay, &countdown).await;
        let result = timeout(Duration::from_secs(20), connect(&vault, &endpoint)).await;
        match result {
            Ok(Ok(connection)) => return Ok(connection),
            Ok(Err(error)) if !retryable_connection_error(&error) => {
                return Err(error);
            }
            _ => delay = (delay * 2).min(15),
        }
    }
}

impl FileBrowser {
    pub(super) fn auto_resume(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let copy = &mut self.transfers.jobs[index];
        let Some(endpoint) = copy.request.primary_remote().cloned() else {
            return;
        };
        let side = endpoint.side.index();
        let previous = self.remote[side]
            .connection
            .as_ref()
            .map(|(client, _)| Arc::downgrade(client));
        let vault = self.hosts.read(cx).vault();
        let mut status = copy.job.state().clone();
        if !status.borrow_and_update().needs_connection() {
            return;
        }
        let (tx, mut countdown) = watch::channel(1);
        copy.retry_in = 1;
        let mut task = self.ssh.executor().spawn(async move {
            tokio::select! {
                biased;
                _ = status.changed() => None,
                result = reconnect(vault, endpoint, tx) => Some(result),
            }
        });
        copy.reconnect = Some(cx.spawn_in(w, async move |page, cx| {
            let result = loop {
                tokio::select! {
                    result = &mut task => break result,
                    tick = countdown.changed() => {
                        if tick.is_err() {
                            break task.await;
                        }
                        let seconds = *countdown.borrow_and_update();
                        if page.update(cx, |page, cx| {
                            page.transfers.jobs[index].retry_in = seconds;
                            cx.notify();
                        }).is_err() {
                            return;
                        }
                    }
                }
            };
            let _ = page.update(cx, |page, cx| {
                let copy = &mut page.transfers.jobs[index];
                copy.reconnect = None;
                if !copy.job.state().borrow().needs_connection() {
                    return;
                }
                match result {
                    Ok(Some(Ok(client))) => {
                        if copy.job.resume(client.clone()).is_ok() {
                            // A user may have switched either pane during the outage.
                            let pane = &mut page.remote[side];
                            if let Some((current, _)) = &mut pane.connection
                                && previous.is_some_and(|old| old.ptr_eq(&Arc::downgrade(current)))
                                && current.identity() == client.identity()
                            {
                                *current = client;
                                pane.error = None;
                            }
                        }
                    }
                    Ok(None) => {}
                    _ => copy.reconnect_error = Some("Reconnect to resume".into()),
                }
                cx.notify();
            });
        }));
    }
}
