use super::themes::ThemeProtocol;
use super::{HostsPage, style::*};
use crate::theme::palette;
use crate::{icons::icon, ui::*};
use anyhow::Result;
use gpui::{prelude::*, *};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::{DropdownMenu, PopupMenuItem};
use terust_model::{
    Authentication, BackspaceMode, Endpoint, Host, HostGroup, HostId, HostProfile, SshTarget,
};
use terust_vault::Vault;

actions!(host_editor, [NextField, PreviousField]);

pub(super) fn host_field(state: &Entity<InputState>, w: &Window, cx: &App) -> Div {
    let focused = state.focus_handle(cx).is_focused(w);
    row()
        .w_full()
        .min_h(px(36.))
        .flex_none()
        .px(px(9.))
        .gap(px(5.))
        .rounded(px(10.))
        .border_1()
        .border_color(rgb(if focused { BLUE } else { palette().edge }))
}

pub(super) fn host_input(state: &Entity<InputState>) -> Input {
    Input::new(state)
        .appearance(false)
        .bordered(false)
        .text_size(px(14.))
        .min_w_0()
        .flex_1()
        .px_0()
}

fn details_section() -> Div {
    section()
        .flex_none()
        .gap(px(10.))
        .rounded(px(10.))
        .line_height(px(16.))
}

pub(super) fn init(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("tab", NextField, Some("HostEditor")),
        KeyBinding::new("shift-tab", PreviousField, Some("HostEditor")),
    ]);
}

pub(super) struct Editor {
    scroll: ScrollHandle,
    pub(super) telnet: super::telnet::TelnetEditor,
    pub(super) id: Option<HostId>,
    pub(super) revision: i64,
    pub(super) focus: FocusHandle,
    pub(super) label: Entity<InputState>,
    pub(super) address: Entity<InputState>,
    pub(super) port: Entity<InputState>,
    pub(super) user: Entity<InputState>,
    pub(super) password: Entity<InputState>,
    pub(super) password_changed: bool,
    pub(super) show_password: bool,
    pub(super) reveal_password: bool,
    pub(super) advanced_expanded: bool,
    pub(super) ssh_theme: Option<String>,
    pub(super) gallery: Option<(ThemeProtocol, ScrollHandle)>,
    pub(super) agent_forwarding: bool,
    pub(super) mosh_command: Entity<InputState>,
    pub(super) host_chain: Vec<HostId>,
    pub(super) chain: Option<super::chain::Draft>,
    pub(super) options: terust_model::SshOptions,
    pub(super) ssh_encoding: super::encoding::EncodingPicker,
    pub(super) options_changed: bool,
    pub(super) option_draft: Option<super::options::Draft>,
    pub(super) parent: Option<Box<Editor>>,
    pub(super) backspace: BackspaceMode,
    pub(super) forwarding_popup: Option<Entity<gpui_component::menu::PopupMenu>>,
    group: Entity<InputState>,
    pub(super) tags: super::tags::TagEditor,
    pub(super) authentication: Authentication,
    pub(super) credential: Option<super::credentials::Kind>,
    pub(super) fido: Option<super::keychain::Enrollment>,
    pub(super) query: Entity<InputState>,
    pub(super) saving: Option<Task<()>>,
}

impl HostsPage {
    pub(crate) fn connect_from_editor(&mut self, cx: &mut Context<Self>) {
        if self.editor.as_ref().is_none_or(|e| e.address_missing(cx)) {
            return;
        }
        match self.persist(cx) {
            Ok(host) => self.connect_host(host, cx),
            Err(error) => self.report_error(error.to_string(), cx),
        }
    }

    pub(super) fn set_host_group(
        &mut self,
        group: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = self.editor.as_ref() else {
            return;
        };
        let value = group.unwrap_or_default();
        editor
            .group
            .update(cx, |state, cx| state.set_value(value, w, cx));
        cx.notify();
    }
}

pub(super) fn field<T: 'static>(
    value: &str,
    hint: &'static str,
    w: &mut Window,
    cx: &mut Context<T>,
) -> Entity<InputState> {
    cx.new(|cx| {
        InputState::new(w, cx)
            .placeholder(hint)
            .default_value(value.to_owned())
    })
}

pub(super) fn port_field(
    port: u16,
    default: u16,
    w: &mut Window,
    cx: &mut Context<HostsPage>,
) -> Entity<InputState> {
    port_input((port != default).then_some(port), default, w, cx)
}

fn port_input(
    port: Option<u16>,
    default: u16,
    w: &mut Window,
    cx: &mut Context<HostsPage>,
) -> Entity<InputState> {
    cx.new(|cx| {
        InputState::new(w, cx)
            .placeholder(default.to_string())
            .default_value(port.map(|port| port.to_string()).unwrap_or_default())
            .validate(|s, _| {
                s.is_empty() || (s.bytes().all(|b| b.is_ascii_digit()) && s.parse::<u16>().is_ok())
            })
    })
}

pub(super) fn password_field(
    password: &str,
    w: &mut Window,
    cx: &mut Context<HostsPage>,
) -> Entity<InputState> {
    cx.new(|cx| {
        InputState::new(w, cx)
            .placeholder("Password")
            .masked(true)
            .default_value(password.to_owned())
    })
}

pub(super) struct EditorSeed<'a> {
    pub options: terust_model::SshOptions,
    pub host: Option<&'a Host>,
    pub group: Option<&'a str>,
    pub password: &'a str,
    pub telnet_password: &'a str,
    pub ssh_port: Option<u16>,
    pub tags: Vec<String>,
}

impl Editor {
    pub(super) fn new(seed: EditorSeed<'_>, w: &mut Window, cx: &mut Context<HostsPage>) -> Self {
        let EditorSeed {
            options,
            host,
            group,
            password,
            telnet_password,
            ssh_port,
            tags,
        } = seed;
        let authentication =
            host.map_or(Authentication::Password, |h| h.profile.target.auth.clone());
        let show_password = authentication == Authentication::Password || !password.is_empty();
        let editor = Self {
            scroll: ScrollHandle::new(),
            id: host.map(|h| h.id),
            revision: host.map_or(0, |h| h.revision),
            focus: cx.focus_handle(),
            label: field(host.map_or("", |h| &h.profile.label), "Label", w, cx),
            address: field(
                host.map_or("", |h| &h.profile.target.endpoint.address),
                "IP or Hostname",
                w,
                cx,
            ),
            user: field(
                host.map_or("", |h| &h.profile.target.username),
                "Username",
                w,
                cx,
            ),
            port: port_input(ssh_port, 22, w, cx),
            password: password_field(password, w, cx),
            telnet: super::telnet::TelnetEditor::new(
                host.and_then(|h| h.profile.telnet.as_ref()),
                telnet_password,
                w,
                cx,
            ),
            password_changed: false,
            show_password,
            reveal_password: false,
            advanced_expanded: host.is_none(),
            ssh_theme: host.and_then(|h| h.profile.ssh_theme.clone()),
            gallery: None,
            agent_forwarding: host.is_some_and(|h| h.profile.agent_forwarding),
            mosh_command: field(
                options.mosh.as_deref().unwrap_or(""),
                terust_model::SshOptions::MOSH_DEFAULT,
                w,
                cx,
            ),
            host_chain: host
                .map(|h| h.profile.host_chain.clone())
                .unwrap_or_default(),
            chain: None,
            ssh_encoding: super::encoding::EncodingPicker::new(
                options.encoding.as_deref(),
                true,
                w,
                cx,
            ),
            options,
            options_changed: false,
            option_draft: None,
            parent: None,
            backspace: host.map_or(BackspaceMode::Default, |h| h.profile.backspace),
            forwarding_popup: None,
            group: field(
                host.map_or(group.unwrap_or(""), |h| &h.profile.group),
                "Parent Group",
                w,
                cx,
            ),
            tags: super::tags::TagEditor::new(tags, w, cx),
            authentication,
            credential: None,
            fido: None,
            query: cx.new(|cx| InputState::new(w, cx).validate(|s, _| !s.contains(['\r', '\n']))),
            saving: None,
        };
        cx.subscribe_in(&editor.password, w, |page, input, event, _, _| {
            if matches!(event, InputEvent::Change)
                && let Some(editor) = &mut page.editor
                && editor.password == *input
            {
                editor.password_changed = true;
            }
        })
        .detach();
        cx.subscribe_in(&editor.telnet.password, w, |page, input, event, _, _| {
            if matches!(event, InputEvent::Change)
                && let Some(editor) = &mut page.editor
                && editor.telnet.enabled
                && editor.telnet.password == *input
            {
                editor.telnet.password_changed = true;
            }
        })
        .detach();
        super::credentials::subscribe(&editor.query, w, cx);
        cx.subscribe_in(&editor.group, w, |page, input, event, w, cx| {
            if matches!(event, InputEvent::Change)
                && let Some(editor) = &page.editor
                && editor.group == *input
                && let Err(error) = editor.set_port_hint(&page.vault, w, cx)
            {
                page.report_error(error.to_string(), cx);
            }
        })
        .detach();
        for field in [
            &editor.address,
            &editor.label,
            &editor.group,
            &editor.port,
            &editor.user,
            &editor.password,
            &editor.mosh_command,
            &editor.telnet.port,
            &editor.telnet.user,
            &editor.telnet.password,
        ] {
            let owner = editor.address.downgrade();
            cx.subscribe_in(field, w, move |page, input, event, _, cx| {
                if page
                    .editor
                    .as_ref()
                    .is_none_or(|e| e.address.downgrade() != owner)
                {
                    return;
                }
                if matches!(event, InputEvent::Change) {
                    if let Some(editor) = &mut page.editor
                        && editor.parent.is_none()
                        && (!page.forwarding_open || page.session_editor)
                    {
                        if editor.mosh_command == *input && editor.options.mosh.is_some() {
                            editor.options.mosh = Some(input.read(cx).value().to_string());
                            editor.options_changed = true;
                        }
                        let timer = cx
                            .background_executor()
                            .timer(std::time::Duration::from_millis(500));
                        editor.saving = Some(cx.spawn(async move |page, cx| {
                            timer.await;
                            let _ = page.update(cx, |page, cx| {
                                if let Some(editor) = &mut page.editor {
                                    editor.saving = None;
                                    if !editor.address_missing(cx) {
                                        page.error = page.persist(cx).err().map(|e| e.to_string());
                                    }
                                    cx.notify();
                                }
                            });
                        }));
                    }
                    cx.notify();
                } else if matches!(event, InputEvent::Focus)
                    && let Some(editor) = &mut page.editor
                {
                    editor.credential = None;
                    cx.notify();
                } else if matches!(event, InputEvent::Blur)
                    && page
                        .editor
                        .as_ref()
                        .is_some_and(|e| e.id.is_some() && !e.address_missing(cx))
                {
                    page.error = page.persist(cx).err().map(|e| e.to_string());
                    cx.notify();
                }
            })
            .detach();
        }
        editor
    }

    pub(super) fn set_port_hint(
        &self,
        vault: &Vault,
        w: &mut Window,
        cx: &mut Context<HostsPage>,
    ) -> Result<()> {
        let port = vault.group_ssh_port(self.group.read(cx).value().trim())?;
        self.port.update(cx, |state, cx| {
            state.set_placeholder(port.to_string(), w, cx);
        });
        Ok(())
    }

    pub(super) fn address_missing(&self, cx: &App) -> bool {
        self.address.read(cx).value().trim().is_empty()
    }
    pub(super) fn inherits_ssh_port(&self, cx: &App) -> bool {
        self.port.read(cx).value().trim().is_empty()
    }
    pub(super) fn profile(&self, cx: &App) -> Result<HostProfile> {
        let value = |f: &Entity<InputState>| f.read(cx).value().trim().to_owned();
        let address = value(&self.address);
        let label = value(&self.label);
        let port = value(&self.port);
        let target = SshTarget {
            endpoint: Endpoint {
                address: address.clone(),
                port: if port.is_empty() { 22 } else { port.parse()? },
            },
            username: value(&self.user),
            auth: self.authentication.clone(),
        };
        target.validate_profile()?;
        Ok(HostProfile {
            label: if label.is_empty() { address } else { label },
            group: value(&self.group),
            ssh_theme: self.ssh_theme.clone(),
            agent_forwarding: self.agent_forwarding,
            host_chain: self.host_chain.clone(),
            backspace: self.backspace,
            telnet: self.telnet.profile(cx)?,
            target,
        })
    }
}

impl Editor {
    fn focused_section(&self, w: &Window, cx: &App) -> Option<usize> {
        // Indices are the direct children of editor-scroll, starting with Personal.
        [
            (1, &[&self.address][..]),
            (2, &[&self.label, &self.group, &self.tags.input][..]),
            (4, &[&self.port, &self.user, &self.password][..]),
        ]
        .into_iter()
        .find(|(_, fields)| fields.iter().any(|f| f.focus_handle(cx).is_focused(w)))
        .map(|(section, _)| section)
    }

    fn move_focus(&self, forward: bool, w: &mut Window, cx: &App) {
        let previous = self.focused_section(w, cx);
        if forward {
            w.focus_next();
        } else {
            w.focus_prev();
        }
        if let Some(section) = self.focused_section(w, cx)
            && Some(section) != previous
        {
            self.scroll.scroll_to_top_of_item(section);
        }
    }

    fn group_row(&self, groups: &[HostGroup], w: &Window, cx: &mut Context<HostsPage>) -> Div {
        let mut line = host_field(&self.group, w, cx)
            .child(icon("groups", 14., palette().placeholder))
            .child(host_input(&self.group));
        if groups.is_empty() {
            return line;
        }
        let current = self.group.read(cx).value().trim().to_owned();
        let choices: Vec<_> = groups
            .iter()
            .map(|group| {
                (
                    group.name.clone(),
                    super::groups::group_path_label(groups, &group.name),
                )
            })
            .collect();
        let page = cx.weak_entity();
        line = line.child(
            div().debug_selector(|| "host-group-picker".into()).child(
                Button::new("host-group-picker")
                    .ghost()
                    .tab_stop(false)
                    .compact()
                    .w(px(20.))
                    .h(px(26.))
                    .child(crate::icons::icon("chevron-down", 14., palette().muted))
                    .dropdown_menu_with_anchor(Corner::BottomRight, move |menu, _, _| {
                        let clear_page = page.clone();
                        let menu = menu.min_w(px(240.)).item(
                            PopupMenuItem::element(move |_, _| {
                                row()
                                    .id("host-group-none")
                                    .debug_selector(|| "host-group-none".into())
                                    .flex_1()
                                    .justify_between()
                                    .text_color(rgb(palette().muted))
                                    .child("No group")
                            })
                            .on_click(move |_, w, cx| {
                                let _ = clear_page.update(cx, |page, cx| {
                                    page.set_host_group(None, w, cx);
                                });
                            }),
                        );
                        choices
                            .iter()
                            .enumerate()
                            .fold(menu, |menu, (idx, (name, path))| {
                                let target = name.clone();
                                let label = path.clone();
                                let selected = current == *name;
                                let page = page.clone();
                                menu.item(
                                    PopupMenuItem::element(move |_, _| {
                                        row()
                                            .id(("host-group-option", idx))
                                            .debug_selector(move || {
                                                format!("host-group-option-{idx}")
                                            })
                                            .flex_1()
                                            .justify_between()
                                            .gap_2()
                                            .child(div().truncate().child(label.clone()))
                                            .when(selected, |s| {
                                                s.child(div().text_color(rgb(BLUE)).child("✓"))
                                            })
                                    })
                                    .on_click(
                                        move |_, w, cx| {
                                            let _ = page.update(cx, |page, cx| {
                                                page.set_host_group(Some(target.clone()), w, cx);
                                            });
                                        },
                                    ),
                                )
                            })
                    }),
            ),
        );
        line
    }

    pub(super) fn render(
        &self,
        page: &HostsPage,
        w: &Window,
        cx: &mut Context<HostsPage>,
    ) -> Stateful<Div> {
        let picking = self.parent.is_some() || (page.forwarding_open && !page.session_editor);
        let drawer = col()
            .id("editor")
            .debug_selector(|| "editor".into())
            .track_focus(&self.focus)
            .w(px(DRAWER_WIDTH))
            .max_w(relative(HOST_DRAWER_MAX_RATIO))
            .h_full()
            .flex_shrink_0()
            .bg(rgb(palette().canvas))
            .text_color(rgb(palette().ink))
            .text_size(px(14.))
            .border_l_1()
            .border_color(rgb(palette().line));
        if let Some(panel) = page.enrollment_panel(self, w, cx) {
            return drawer.tab_group().child(panel);
        }
        if let Some(chain) = &self.chain {
            return drawer.child(chain.render(self, page, cx));
        }
        if let Some(draft) = &self.option_draft
            && !draft.is_picker()
        {
            return drawer.tab_group().child(draft.render(self, w, cx));
        }
        if let Some((protocol, scroll)) = &self.gallery {
            return drawer.child(self.theme_gallery(*protocol, scroll, cx));
        }
        drawer
            .key_context("HostEditor")
            .tab_group()
            .on_action(cx.listener(|page, _: &NextField, w, cx| {
                if let Some(editor) = &page.editor {
                    editor.move_focus(true, w, cx);
                }
            }))
            .on_action(cx.listener(|page, _: &PreviousField, w, cx| {
                if let Some(editor) = &page.editor {
                    editor.move_focus(false, w, cx);
                }
            }))
            .when(picking, |s| {
                s.child(
                    row()
                        .h(px(56.))
                        .flex_none()
                        .px(px(5.))
                        .gap(px(10.))
                        .bg(rgb(palette().surface))
                        .child(
                            action("close-editor", "")
                                .child(crate::icons::icon("arrow-left", 18., palette().ink))
                                .on_click(cx.listener(|s, _, w, cx| {
                                    if s.return_to_chain(None, w, cx) {
                                        return;
                                    }
                                    s.editor = None;
                                    s.close_editor(w, cx)
                                })),
                        )
                        .child(
                            col()
                                .flex_1()
                                .line_height(px(19.))
                                .child(heading("New Host"))
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(rgb(palette().muted))
                                        .child("Personal vault"),
                                ),
                        )
                        .child(
                            action("editor-connect", "Save")
                                .when(self.address_missing(cx), |s| {
                                    s.opacity(0.45).cursor_default()
                                })
                                .when(!self.address_missing(cx), |s| {
                                    s.text_color(rgb(BLUE))
                                        .on_click(cx.listener(|s, _, w, cx| s.close_editor(w, cx)))
                                }),
                        ),
                )
            })
            .when(!picking, |s| {
                s.child(
                    row()
                        .h(px(56.))
                        .flex_shrink_0()
                        .pl(px(15.))
                        .pr(px(2.))
                        .bg(rgb(palette().surface))
                        .child(
                            heading(if self.id.is_none() {
                                "New Host"
                            } else {
                                "Host Details"
                            })
                            .flex_1(),
                        )
                        .when(self.saving.is_some(), |s| {
                            s.child(
                                row()
                                    .id("host-saving")
                                    .tooltip(|w, cx| {
                                        gpui_component::tooltip::Tooltip::new("Editing in progress")
                                            .build(w, cx)
                                    })
                                    .child("..")
                                    .child(icon("pencil", 12., palette().ink)),
                            )
                        })
                        .when(!page.session_editor, |s| {
                            s.child(
                                action("host-editor-more", "")
                                    .child(icon("more-horizontal", 20., palette().ink))
                                    .on_click(cx.listener(|s, event: &ClickEvent, w, cx| {
                                        s.show_editor_menu(event.position(), w, cx)
                                    })),
                            )
                        })
                        .child(
                            action("close-editor", "")
                                .child(icon("close-drawer", 22., palette().ink))
                                .on_click(cx.listener(|s, _, w, cx| s.close_editor(w, cx))),
                        ),
                )
            })
            .child(
                col()
                    .id("editor-scroll")
                    .debug_selector(|| "editor-scroll".into())
                    .track_scroll(&self.scroll)
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p(px(15.))
                    .gap(px(15.))
                    .child(
                        row()
                            .flex_none()
                            .h(px(51.))
                            .px(px(20.))
                            .gap(px(10.))
                            .rounded(px(10.))
                            .bg(rgb(palette().surface))
                            .child(icon("vault-solid", 16., palette().ink))
                            .child(div().flex_1().child("Personal"))
                            .child(
                                Button::new("host-vault")
                                    .ghost()
                                    .compact()
                                    .tab_stop(false)
                                    .child(icon("chevron-down", 14., palette().ink))
                                    .dropdown_menu_with_anchor(Corner::TopRight, |menu, _, _| {
                                        menu.item(PopupMenuItem::new("Personal").checked(true))
                                    }),
                            ),
                    )
                    .child(
                        details_section().child(heading("Address")).child(
                            row()
                                .id("host-address")
                                .debug_selector(|| "host-address".into())
                                .w_full()
                                .gap(px(10.))
                                .child(
                                    row()
                                        .size(px(36.))
                                        .justify_center()
                                        .rounded_lg()
                                        .bg(rgb(palette().badge))
                                        .text_color(rgb(0xffffff))
                                        .child(crate::icons::icon("server", 22., 0xffffff)),
                                )
                                .child(
                                    host_field(&self.address, w, cx)
                                        .flex_1()
                                        .min_w_0()
                                        .child(host_input(&self.address)),
                                ),
                        ),
                    )
                    .child(
                        details_section()
                            .child(heading("General"))
                            .child(
                                host_field(&self.label, w, cx)
                                    .id("host-label")
                                    .debug_selector(|| "host-label".into())
                                    .child(host_input(&self.label)),
                            )
                            .child(self.group_row(&page.groups, w, cx))
                            .child(self.tags.render(w, cx))
                            .child(self.backspace_menu(cx)),
                    )
                    .child(
                        row()
                            .h(px(56.))
                            .flex_none()
                            .rounded(px(10.))
                            .bg(rgb(palette().surface))
                            .justify_center()
                            .gap_2()
                            .text_color(rgb(palette().muted))
                            .child("Share this host")
                            .child(icon("users", 18., palette().muted)),
                    )
                    .child(
                        details_section()
                            .pt(px(15.))
                            .id("ssh-section")
                            .debug_selector(|| "ssh-section".into())
                            .when(!self.advanced_expanded, |s| s.pb(px(10.)))
                            .child(
                                row()
                                    .gap_1()
                                    .child(heading("SSH on"))
                                    .child(
                                        host_field(&self.port, w, cx)
                                            .min_h(px(28.))
                                            .h(px(28.))
                                            .id("host-port")
                                            .debug_selector(|| "host-port".into())
                                            .w(px(78.))
                                            .child(host_input(&self.port).h(px(26.))),
                                    )
                                    .child("port"),
                            )
                            .child(self.credentials(&page.hosts, &page.keys, cx))
                            .child(self.advanced_options(page, cx)),
                    )
                    .child(self.telnet_section(cx))
                    .when_some(self.id, |d, id| {
                        d.child(
                            details_section().child(
                                row().justify_between().child(heading("MCP Access")).child(
                                    action("mcp-access", "Manage")
                                        .text_color(rgb(BLUE))
                                        .on_click(cx.listener(move |_, _, _, cx| {
                                            cx.emit(super::OpenMcp(id))
                                        })),
                                ),
                            ),
                        )
                    }),
            )
            .when_some(page.error.clone(), |s, e| {
                s.child(
                    col()
                        .px_4()
                        .text_color(rgb(palette().error))
                        .child(e)
                        .child(
                            action("discard-invalid", "Discard unsaved changes").on_click(
                                cx.listener(|s, _, w, cx| {
                                    s.editor = None;
                                    s.close_editor(w, cx);
                                }),
                            ),
                        ),
                )
            })
            .when(!picking, |s| {
                s.child(
                    col().w_full().py(px(20.)).px(px(15.)).child(
                        action("editor-connect", "Connect")
                            .w_full()
                            .h(px(36.))
                            .justify_center()
                            .when(self.address_missing(cx), |s| {
                                s.bg(rgb(palette().hover))
                                    .text_color(rgb(palette().muted))
                                    .cursor_default()
                            })
                            .when(!self.address_missing(cx), |s| {
                                s.bg(rgb(BLUE))
                                    .text_color(rgb(0xffffff))
                                    .on_click(cx.listener(|s, _, _, cx| s.connect_from_editor(cx)))
                            }),
                    ),
                )
            })
    }
}
