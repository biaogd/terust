use super::{OpenSession, SessionAction, SessionKind, Terminal, Workspace};
use crate::hosts::{Destination, HostLaunch};
use anyhow::{Context as _, Result, ensure};
use gpui::{prelude::*, *};
use terust_model::{Host, HostId};
use zeroize::Zeroizing;

impl Workspace {
    pub(super) fn launch_hosts(
        &mut self,
        launch: &HostLaunch,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let vault = self.hosts.read(cx).vault();
        if matches!(launch.destination, Destination::Telnet) {
            // Never resolve an SSH key, password or startup script for Telnet.
            let logins = launch
                .hosts
                .iter()
                .map(|&(id, revision)| vault.telnet_login(id, revision))
                .collect::<Result<Vec<_>>>()?;
            for (host, password) in logins {
                let tab = self.telnet_tab(host, password, w, cx)?;
                self.open_tab(tab, w, cx);
            }
            return Ok(());
        }
        let requests = launch
            .hosts
            .iter()
            .map(|&(id, revision)| {
                let login = vault.login(id)?;
                if matches!(launch.destination, Destination::Mosh) {
                    ensure!(
                        login.credentials.options.mosh.is_some(),
                        "Mosh is no longer enabled."
                    );
                }
                ensure!(
                    login.host.revision == revision,
                    "Host settings changed. Select the host again."
                );
                Ok(OpenSession::Ssh(
                    Box::new(login.host.profile),
                    Box::new(login.credentials),
                    Some(id),
                ))
            })
            .collect::<Result<Vec<_>>>()?;
        match launch.destination {
            Destination::Mosh => {
                for request in requests {
                    self.open(&request, w, cx);
                }
            }
            Destination::Window => {
                let executor = self.ssh.executor().clone();
                let hosts = self.hosts.clone();
                cx.defer(move |cx| {
                    if let Err(e) = crate::open_window(
                        vault,
                        executor,
                        crate::WindowStart::Sessions(requests),
                        cx,
                    ) {
                        hosts.update(cx, |page, cx| page.report_error(e.to_string(), cx));
                    }
                });
            }
            Destination::Workspace(existing) => {
                if let Some(id) = existing {
                    ensure!(
                        requests.len() == 1
                            && self.splits.get(&id).is_some_and(|s| s.companion.is_none()),
                        "Workspace is no longer available."
                    );
                }
                let mut owner = existing;
                for request in requests {
                    let tab = self
                        .start_session(&request, w, cx)
                        .context("Cannot open SSH session")?;
                    let id = tab.1.entity_id();
                    if let Some(upper) = owner.take() {
                        self.splits
                            .get_mut(&upper)
                            .context("Workspace was closed")?
                            .companion = Some(id);
                        self.open_tab(tab, w, cx);
                    } else {
                        self.open_tab(tab, w, cx);
                        self.split_horizontal(id, w, cx);
                        owner = Some(id);
                    }
                }
            }
            Destination::Telnet => unreachable!(),
        }
        Ok(())
    }

    fn telnet_tab(
        &self,
        host: Host,
        password: Option<Zeroizing<String>>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(String, Entity<Terminal>)> {
        let id = host.id;
        let revision = host.revision;
        let telnet = host.profile.telnet.context("Telnet is not configured.")?;
        let title = host.profile.label;
        let mut endpoint = host.profile.target.endpoint;
        endpoint.port = telnet.port;
        let detail = endpoint.to_string();
        let session = terust_session::telnet::open(
            self.ssh.executor(),
            terust_session::telnet::Config {
                address: endpoint.address,
                port: telnet.port,
                username: telnet.username,
                encoding: telnet.encoding,
                term: crate::preferences::get(cx).term.name(),
                password,
            },
        );
        let view = cx.new(|cx| {
            let mut t = Terminal::new(session, detail, SessionKind::Telnet, w, cx);
            t.set_title(title.clone());
            t.set_backspace(host.profile.backspace);
            t.apply_settings(&self.terminal_settings, cx);
            t.set_theme_override(telnet.theme, cx);
            t
        });
        cx.subscribe_in(
            &view,
            w,
            move |ws, terminal, action: &SessionAction, w, cx| match action {
                SessionAction::Restart { automatic: false } => {
                    ws.restart_telnet(terminal, id, revision, w, cx)
                }
                SessionAction::Close => ws.close(terminal.entity_id(), w, cx),
                _ => cx.notify(),
            },
        )
        .detach();
        Ok((title, view))
    }

    fn restart_telnet(
        &mut self,
        old: &Entity<Terminal>,
        id: HostId,
        revision: i64,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self.tabs.iter().position(|(_, t)| t == old) else {
            return;
        };
        let vault = self.hosts.read(cx).vault();
        match vault
            .telnet_login(id, revision)
            .and_then(|(h, p)| self.telnet_tab(h, p, w, cx))
        {
            Ok(tab) => {
                let view = tab.1.clone();
                self.tabs[index] = tab;
                self.replace_split_session(old.entity_id(), view.entity_id());
                if self.active.as_ref() == Some(old) {
                    self.activate(Some(view), w, cx);
                }
            }
            Err(e) => old.update(cx, |t, cx| t.report_reconnect_error(e.to_string(), cx)),
        }
    }
}
