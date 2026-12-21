use super::{HostsPage, OpenSession, editor::field, style::*};
use crate::theme::palette;
use crate::ui::{col, row};
use anyhow::{Context as _, Result, bail, ensure};
use gpui::{prelude::*, *};
use gpui_component::input::{Input, InputState};
use terust_model::{Authentication, Endpoint, HostProfile, SshTarget};

pub(super) struct QuickConnection {
    target: SshTarget,
    username: Entity<InputState>,
    editing_username: bool,
    show_options: bool,
}

fn parse_target(command: &str, default_user: &str) -> Result<SshTarget> {
    let mut arguments = command.split_whitespace();
    let destination = arguments.next().context("Enter an SSH destination.")?;
    let port = match arguments.next() {
        None => 22,
        Some("-p") => arguments
            .next()
            .context("Enter a port after -p.")?
            .parse::<u16>()
            .context("Enter a valid SSH port.")?,
        Some(_) => bail!("Enter ssh user@hostname or ssh user@hostname -p port."),
    };
    ensure!(
        arguments.next().is_none(),
        "Unexpected arguments after the SSH port."
    );
    let (username, address) = destination
        .rsplit_once('@')
        .unwrap_or((default_user, destination));
    let target = SshTarget {
        endpoint: Endpoint {
            address: address.into(),
            port,
        },
        username: username.into(),
        auth: Authentication::Password,
    };
    target.validate()?;
    Ok(target)
}

impl HostsPage {
    pub(crate) fn quick_request(query: &str) -> Result<OpenSession> {
        let user = terust_platform::local_user().unwrap_or_default();
        let target = parse_target(query.strip_prefix("ssh ").unwrap_or(query), &user)?;
        Ok(OpenSession::Ssh(
            Box::new(HostProfile {
                label: target.endpoint.address.clone(),
                target,
                agent_forwarding: false,
                host_chain: Vec::new(),
                ssh_theme: None,
                backspace: Default::default(),
                telnet: None,
                group: String::new(),
            }),
            Default::default(),
            None,
        ))
    }

    pub(super) fn prepare_quick_connection(
        &mut self,
        command: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let default_user = terust_platform::local_user().unwrap_or_default();
        match parse_target(command, &default_user) {
            Ok(target) => {
                self.error = None;
                self.quick_connection = Some(QuickConnection {
                    username: field(&target.username, "Username", w, cx),
                    target,
                    editing_username: false,
                    show_options: false,
                });
                cx.notify();
            }
            Err(error) => self.report_error(error.to_string(), cx),
        }
    }

    fn finish_quick_connection(&mut self, save: bool, cx: &mut Context<Self>) -> Result<()> {
        let Some(quick) = &self.quick_connection else {
            return Ok(());
        };
        let mut target = quick.target.clone();
        target.username = quick.username.read(cx).value().trim().into();
        target.validate()?;
        let profile = HostProfile {
            label: target.endpoint.address.clone(),
            group: self.group.clone().unwrap_or_default(),
            agent_forwarding: false,
            host_chain: Vec::new(),
            ssh_theme: None,
            backspace: Default::default(),
            telnet: None,
            target,
        };
        let id = if save {
            let id = self.vault.save(None, &profile)?;
            self.hosts = self.vault.hosts()?;
            self.select(Some(id));
            Some(id)
        } else {
            None
        };
        self.open(
            OpenSession::Ssh(Box::new(profile), Default::default(), id),
            cx,
        );
        Ok(())
    }
}

impl QuickConnection {
    pub(super) fn render(&self, cx: &Context<HostsPage>) -> Div {
        col()
            .px_4()
            .py_3()
            .gap_2()
            .bg(rgb(palette().surface))
            .child(self.target.endpoint.to_string())
            .child(
                row()
                    .gap_2()
                    .when(self.editing_username, |view| {
                        view.child(Input::new(&self.username))
                    })
                    .when(!self.editing_username, |view| {
                        view.child(self.username.read(cx).value()).child(
                            action("quick-edit-user", "Edit").on_click(cx.listener(
                                |page, _, w, cx| {
                                    if let Some(quick) = &mut page.quick_connection {
                                        quick.editing_username = true;
                                        quick.username.focus_handle(cx).focus(w);
                                        cx.notify();
                                    }
                                },
                            )),
                        )
                    }),
            )
            .child(
                row()
                    .gap_2()
                    .child(Self::proceed("quick-save", "Continue & Save", true, cx))
                    .child(
                        action("quick-options", "▾").on_click(cx.listener(|page, _, _, cx| {
                            if let Some(quick) = &mut page.quick_connection {
                                quick.show_options = !quick.show_options;
                                cx.notify();
                            }
                        })),
                    ),
            )
            .when(self.show_options, |panel| {
                panel.child(row().child(Self::proceed("quick-continue", "Continue", false, cx)))
            })
    }

    fn proceed(
        id: &'static str,
        title: &'static str,
        save: bool,
        cx: &Context<HostsPage>,
    ) -> Stateful<Div> {
        action(id, title).on_click(cx.listener(move |page, _, _, cx| {
            if let Err(error) = page.finish_quick_connection(save, cx) {
                page.report_error(error.to_string(), cx);
            }
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::parse_target;

    #[test]
    fn quick_ssh_parses_the_reference_command() {
        let target = parse_target("loopback-qa@127.0.0.1 -p 64690", "default").unwrap();
        assert_eq!(target.username, "loopback-qa");
        assert_eq!(target.endpoint.address, "127.0.0.1");
        assert_eq!(target.endpoint.port, 64690);
        let default = parse_target("127.0.0.1", "default").unwrap();
        assert_eq!(default.username, "default");
        assert_eq!(default.endpoint.port, 22);
        for invalid in [
            "",
            "test -p",
            "test -p 0",
            "test -p 65536",
            "test -p 22 surplus",
        ] {
            assert!(parse_target(invalid, "default").is_err(), "{invalid}");
        }
    }
}
