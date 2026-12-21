use super::{
    Editor, HostsPage, InputEvent, InputState,
    editor::{field, host_field, host_input, password_field},
    style::*,
};
use crate::{
    icons::icon,
    theme::palette,
    ui::{col, row},
};
use gpui::{prelude::*, *};
use gpui_component::{
    button::{Button, ButtonVariants},
    input::Escape as InputEscape,
    menu::{DropdownMenu, PopupMenuItem},
};
use terust_model::{Endpoint, ProxyKind, SshOptions, SshProxy, StartupSnippet};

type Field = Entity<InputState>;

pub(super) enum Draft {
    Proxy {
        kind: ProxyKind,
        host: Field,
        port: Field,
        user: Field,
        password: Field,
    },
    Environment(Vec<(Field, Field)>),
    Startup(Field, Vec<StartupSnippet>),
}

fn observe(input: &Field, cx: &mut Context<HostsPage>) {
    cx.subscribe(input, |_, _, _: &InputEvent, cx| cx.notify())
        .detach();
}

fn variable(
    name: &str,
    value: &str,
    w: &mut Window,
    cx: &mut Context<HostsPage>,
) -> (Field, Field) {
    let name = field(name, "Variable", w, cx);
    let value = field(value, "Value", w, cx);
    observe(&name, cx);
    observe(&value, cx);
    (name, value)
}

fn port_for(kind: ProxyKind) -> &'static str {
    match kind {
        ProxyKind::Http => "3128",
        ProxyKind::Socks5 => "1080",
    }
}

impl HostsPage {
    fn edit_option(&mut self, label: &str, w: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        let draft = match label {
            "Startup snippet" => {
                let snippets = match self.vault.snippets() {
                    Ok(list) => list
                        .into_iter()
                        .map(|s| StartupSnippet {
                            label: s.label,
                            script: s.script,
                        })
                        .collect(),
                    Err(e) => return self.report_error(e.to_string(), cx),
                };
                let query = field("", "Startup snippet", w, cx);
                observe(&query, cx);
                query.focus_handle(cx).focus(w);
                Draft::Startup(query, snippets)
            }
            "Proxy" => {
                let p = editor.options.proxy.as_ref();
                let kind = p.map_or(ProxyKind::Http, |p| p.kind);
                let host = field(p.map_or("", |p| &p.endpoint.address), "Hostname", w, cx);
                let port = field(
                    &p.map(|p| p.endpoint.port.to_string())
                        .unwrap_or_else(|| port_for(kind).into()),
                    "Port",
                    w,
                    cx,
                );
                let user = field(p.map_or("", |p| &p.username), "Username", w, cx);
                let password = password_field(p.map_or("", |p| p.password.as_str()), w, cx);
                for input in [&host, &port, &user, &password] {
                    observe(input, cx);
                }
                host.focus_handle(cx).focus(w);
                Draft::Proxy {
                    kind,
                    host,
                    port,
                    user,
                    password,
                }
            }
            "Environment Variable" => {
                editor.focus.focus(w);
                Draft::Environment(
                    editor
                        .options
                        .environment
                        .iter()
                        .map(|(n, v)| variable(n, v, w, cx))
                        .collect(),
                )
            }
            _ => return,
        };
        editor.option_draft = Some(draft);
        cx.notify();
    }

    fn draft_mut(&mut self) -> Option<&mut Draft> {
        self.editor.as_mut()?.option_draft.as_mut()
    }

    fn finish_option(
        &mut self,
        options: Option<SshOptions>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        if let Some(options) = options
            && options != editor.options
        {
            let previous = std::mem::replace(&mut editor.options, options);
            let changed = std::mem::replace(&mut editor.options_changed, true);
            if editor.id.is_some()
                && !editor.address_missing(cx)
                && let Err(e) = self.persist(cx)
            {
                if let Some(editor) = &mut self.editor {
                    editor.options = previous;
                    editor.options_changed = changed;
                }
                self.report_error(e.to_string(), cx);
                return;
            }
        }
        if let Some(editor) = &mut self.editor {
            editor.option_draft = None;
            editor.focus.focus(w);
        }
        cx.notify();
    }

    fn set_startup(&mut self, index: Option<usize>, w: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = &self.editor else { return };
        let Some(Draft::Startup(_, choices)) = &editor.option_draft else {
            return;
        };
        let mut options = editor.options.clone();
        options.startup = index.and_then(|i| choices.get(i).cloned());
        self.finish_option(Some(options), w, cx);
    }
}

impl Editor {
    pub(super) fn ssh_fields(
        &self,
        mut panel: Div,
        page: &HostsPage,
        cx: &Context<HostsPage>,
    ) -> Div {
        let startup = self.options.startup.as_ref().map(|s| s.label.clone());
        let proxy = self.options.proxy.as_ref().map(|p| p.endpoint.to_string());
        let count = self.options.environment.len();
        for (label, glyph, summary) in [
            ("Startup snippet", "braces", startup),
            ("Host Chaining", "groups", None),
            ("Proxy", "proxy", proxy),
            (
                "Environment Variable",
                "terminal",
                (count > 0).then(|| count.to_string()),
            ),
        ] {
            if label == "Host Chaining" {
                if self.advanced_expanded || !self.host_chain.is_empty() {
                    panel = panel.child(self.chain_field(page, cx));
                }
                continue;
            }
            if label == "Startup snippet"
                && let Some(Draft::Startup(query, choices)) = &self.option_draft
            {
                let filter = query.read(cx).value().trim().to_lowercase();
                let mut list = col()
                    .id("startup-results")
                    .max_h(px(180.))
                    .overflow_y_scroll();
                let mut found = false;
                for (i, s) in choices
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| s.label.to_lowercase().contains(&filter))
                {
                    found = true;
                    list = list.child(
                        row()
                            .id(("startup", i))
                            .debug_selector(move || format!("startup-{i}"))
                            .h(px(32.))
                            .flex_none()
                            .px_2()
                            .rounded_md()
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(palette().hover)))
                            .child(div().truncate().child(s.label.clone()))
                            .on_click(
                                cx.listener(move |p, _, w, cx| p.set_startup(Some(i), w, cx)),
                            ),
                    );
                }
                panel =
                    panel.child(
                        col()
                            .gap_1()
                            .capture_action(cx.listener(|p, _: &InputEscape, w, cx| {
                                p.finish_option(None, w, cx);
                                cx.stop_propagation();
                            }))
                            .capture_key_down(cx.listener(|p, e: &KeyDownEvent, w, cx| {
                                if e.keystroke.key == "escape" {
                                    p.finish_option(None, w, cx);
                                    cx.stop_propagation();
                                    w.prevent_default();
                                }
                            }))
                            .child(
                                details_input(query).suffix(
                                    action("startup-close", "")
                                        .child(icon("close", 12., palette().muted))
                                        .on_click(
                                            cx.listener(|p, _, w, cx| p.finish_option(None, w, cx)),
                                        ),
                                ),
                            )
                            .when(summary.is_some(), |s| {
                                s.child(action("startup-clear", "Clear").on_click(
                                    cx.listener(|p, _, w, cx| p.set_startup(None, w, cx)),
                                ))
                            })
                            .child(list.when(!found, |s| {
                                s.child(
                                    div()
                                        .debug_selector(|| "startup-empty".into())
                                        .p_2()
                                        .text_color(rgb(palette().muted))
                                        .child("No matching snippets"),
                                )
                            })),
                    );
                continue;
            }
            if !self.advanced_expanded && summary.is_none() {
                continue;
            }
            panel = panel.child(
                row()
                    .id(label)
                    .debug_selector(move || label.into())
                    .h(px(36.))
                    .px_2()
                    .gap_1()
                    .rounded_lg()
                    .border_1()
                    .border_color(rgb(palette().edge))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(palette().hover)))
                    .text_color(rgb(if summary.is_some() {
                        palette().ink
                    } else {
                        palette().placeholder
                    }))
                    .child(icon(glyph, 14., palette().muted))
                    .child(label)
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .text_right()
                            .truncate()
                            .children(summary),
                    )
                    .on_click(cx.listener(move |p, _, w, cx| p.edit_option(label, w, cx))),
            );
        }
        panel
    }
}

impl Draft {
    pub(super) fn is_picker(&self) -> bool {
        matches!(self, Self::Startup(..))
    }

    fn value(&self, editor: &Editor, cx: &App) -> anyhow::Result<SshOptions> {
        let mut options = editor.options.clone();
        match self {
            Self::Proxy {
                kind,
                host,
                port,
                user,
                password,
            } => {
                options.proxy = Some(SshProxy {
                    kind: *kind,
                    endpoint: Endpoint {
                        address: host.read(cx).value().trim().to_owned(),
                        port: port
                            .read(cx)
                            .value()
                            .parse()
                            .map_err(|_| anyhow::anyhow!("Enter a port from 1 to 65535."))?,
                    },
                    username: user.read(cx).value().to_string(),
                    password: password.read(cx).value().to_string().into(),
                });
            }
            Self::Environment(vars) => {
                options.environment = vars
                    .iter()
                    .map(|(n, v)| {
                        (
                            n.read(cx).value().trim().to_owned(),
                            v.read(cx).value().to_string(),
                        )
                    })
                    .collect();
            }
            Self::Startup(..) => unreachable!(),
        }
        options.validate()?;
        Ok(options)
    }

    pub(super) fn render(&self, editor: &Editor, w: &Window, cx: &Context<HostsPage>) -> Div {
        let result = self.value(editor, cx);
        let dirty = result.as_ref().is_ok_and(|o| *o != editor.options);
        let mut body = col()
            .id("ssh-option-body")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .gap_3()
            .p(px(15.));
        let title = match self {
            Self::Proxy {
                kind,
                host,
                port,
                user,
                password,
            } => {
                let page = cx.weak_entity();
                let kind = *kind;
                let label = if kind == ProxyKind::Http {
                    "HTTP"
                } else {
                    "SOCKS5"
                };
                let menu = Button::new("proxy-type")
                    .ghost()
                    .child(div().text_size(DETAILS_TEXT).child(label))
                    .child(icon("chevron-down", 13., palette().muted))
                    .dropdown_menu_with_anchor(Corner::BottomRight, move |mut menu, _, _| {
                        for (choice, name) in
                            [(ProxyKind::Http, "HTTP"), (ProxyKind::Socks5, "SOCKS5")]
                        {
                            let page = page.clone();
                            menu = menu.item(
                                PopupMenuItem::new(name).checked(kind == choice).on_click(
                                    move |_, w, cx| {
                                        let _ = page.update(cx, |page, cx| {
                                            if let Some(Draft::Proxy { kind, port, .. }) =
                                                page.draft_mut()
                                                && choice != *kind
                                            {
                                                *kind = choice;
                                                port.update(cx, |s, cx| {
                                                    s.set_value(port_for(choice), w, cx)
                                                });
                                                cx.notify();
                                            }
                                        });
                                    },
                                ),
                            );
                        }
                        menu
                    });
                body = body.child(
                    section()
                        .flex_none()
                        .child(row().justify_between().child("Type").child(menu))
                        .child(
                            host_field(host, w, cx)
                                .debug_selector(|| "proxy-host".into())
                                .child(host_input(host)),
                        )
                        .child(host_field(port, w, cx).child(host_input(port)))
                        .child(host_field(user, w, cx).child(host_input(user)))
                        .child(
                            host_field(password, w, cx).child(host_input(password).mask_toggle()),
                        ),
                );
                if editor.options.proxy.is_some() {
                    body = body.child(
                        action("proxy-clear", "Clear")
                            .text_color(rgb(palette().error))
                            .on_click(cx.listener(|page, _, w, cx| {
                                let Some(editor) = &page.editor else { return };
                                let mut options = editor.options.clone();
                                options.proxy = None;
                                page.finish_option(Some(options), w, cx);
                            })),
                    );
                    "Edit Proxy"
                } else {
                    "New Proxy"
                }
            }
            Self::Environment(vars) => {
                body = body.child(div().text_color(rgb(palette().muted)).child(
                    "Some SSH servers by default only allow LANG and variables with prefix LC_.",
                ));
                for (i, (name, value)) in vars.iter().enumerate() {
                    body = body.child(
                        section()
                            .flex_none()
                            .child(
                                row().justify_between().child(heading("Variable")).child(
                                    row()
                                        .id(("remove-var", i))
                                        .debug_selector(move || format!("remove-var-{i}"))
                                        .cursor_pointer()
                                        .child(icon("close", 14., palette().muted))
                                        .on_click(cx.listener(move |p, _, _, cx| {
                                            if let Some(Self::Environment(vars)) = p.draft_mut()
                                                && i < vars.len()
                                            {
                                                vars.remove(i);
                                                cx.notify();
                                            }
                                        })),
                                ),
                            )
                            .child(
                                host_field(name, w, cx)
                                    .debug_selector(move || format!("var-name-{i}"))
                                    .child(host_input(name)),
                            )
                            .child(
                                host_field(value, w, cx)
                                    .debug_selector(move || format!("var-value-{i}"))
                                    .child(host_input(value)),
                            ),
                    );
                }
                body = body.child(
                    action("add-variable", "Add a variable")
                        .flex_none()
                        .bg(rgb(palette().surface))
                        .justify_center()
                        .on_click(cx.listener(|p, _, w, cx| {
                            if let Some(Self::Environment(vars)) = p.draft_mut() {
                                vars.push(variable("", "", w, cx));
                                cx.notify();
                            }
                        })),
                );
                "Environment Variables"
            }
            Self::Startup(..) => unreachable!(),
        };
        if let Err(e) = result
            && !matches!(self,Self::Proxy{host,..} if host.read(cx).value().is_empty())
        {
            body = body.child(div().text_color(rgb(palette().error)).child(e.to_string()));
        }
        col()
            .size_full()
            .child(
                row()
                    .flex_none()
                    .h(px(56.))
                    .px_2()
                    .gap_2()
                    .bg(rgb(palette().surface))
                    .child(
                        action("option-back", "")
                            .child(icon("arrow-left", 18., palette().ink))
                            .on_click(cx.listener(|p, _, w, cx| p.finish_option(None, w, cx))),
                    )
                    .child(heading(title).flex_1().min_w_0().truncate())
                    .child(
                        action("option-save", "Save")
                            .bg(rgb(BLUE))
                            .text_color(rgb(0xffffff))
                            .h(px(25.))
                            .when(!dirty, |s| s.opacity(0.45).cursor_default())
                            .when(dirty, |s| {
                                s.on_click(cx.listener(|page, _, w, cx| {
                                    if let Some(editor) = &page.editor
                                        && let Some(draft) = &editor.option_draft
                                        && let Ok(options) = draft.value(editor, cx)
                                    {
                                        page.finish_option(Some(options), w, cx);
                                    }
                                }))
                            }),
                    ),
            )
            .child(body)
    }
}
