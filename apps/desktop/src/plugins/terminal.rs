//! Mount native terminals by window-local identity, independently of tree paths.
use super::{Input, Panel, Renderer, Tree};
use crate::{
    preferences,
    terminal::{SessionAction, SessionKind, Terminal},
};
use anyhow::{Context as _, Result, ensure};
use gpui::{prelude::*, *};
use std::collections::BTreeMap;
use terust_plugin_sdk::{
    host::TerminalOptions,
    patch::Token,
    ui::{Event, Kind},
};

pub(super) struct Mount {
    options: TerminalOptions,
    visible: bool,
    on_close: Token,
}
pub(super) type Mounts = BTreeMap<u64, Mount>;

fn collect(tree: &Tree, next: &mut Mounts) {
    if let Kind::Terminal {
        id,
        options,
        visible,
        on_close,
    } = &tree.kind
    {
        next.insert(
            *id,
            Mount {
                options: options.clone(),
                visible: *visible,
                on_close: on_close.clone(),
            },
        );
    }
    for child in &tree.children {
        collect(child, next);
    }
}

fn mount(
    renderer: &mut Renderer<Panel>,
    id: u64,
    spec: &Mount,
    pressed: bool,
    w: &mut Window,
    cx: &mut Context<Renderer<Panel>>,
) -> Result<()> {
    let access = &renderer.model.access;
    access.check()?;
    let manifest = &access.plugin.info;
    ensure!(manifest.abi >= 8, "Terminal requires ABI 8");
    manifest.review_terminal(&spec.options, pressed)?;
    let ssh = access.lease.connection().context("SSH session closed")?;
    let settings = cx
        .try_global::<preferences::Store>()
        .and_then(|s| s.vault.terminal_settings().ok())
        .unwrap_or_default();
    let session = ssh.open_terminal(
        preferences::get(cx).term.name(),
        spec.options.command.clone(),
    );
    let view = cx.new(|cx| {
        let mut terminal =
            Terminal::new(session, access.target.clone(), SessionKind::Command, w, cx);
        terminal.set_title(spec.options.title.clone());
        terminal.apply_settings(&settings, cx);
        terminal
    });
    let token = spec.on_close.clone();
    cx.subscribe_in(&view, w, move |r, view, action: &SessionAction, _, cx| {
        if matches!(action, SessionAction::Close)
            && r.terminals
                .get(&id)
                .is_some_and(|(v, _)| v.entity_id() == view.entity_id())
        {
            r.terminals.remove(&id);
            let tx = r.model.tx.clone();
            let msg = Input::Input(token.clone(), Event::TerminalClosed(Ok(())));
            cx.spawn(async move |_, _| {
                let _ = tx.send(msg).await;
            })
            .detach();
            cx.notify();
        }
    })
    .detach();
    let focus = view.read(cx).input_focus();
    renderer.terminals.insert(id, (view.into(), focus));
    Ok(())
}

pub(super) fn publish(
    owner: &WeakEntity<Renderer<Panel>>,
    cx: &mut AsyncWindowContext,
    previous: &mut Mounts,
    tree: Tree,
    pressed: bool,
) -> Result<()> {
    let mut next = Mounts::new();
    collect(&tree, &mut next);
    let mut new = None;
    for (&id, spec) in &next {
        if let Some(old) = previous.get(&id) {
            ensure!(
                old.options == spec.options && old.on_close == spec.on_close,
                "Changing a mounted terminal requires a new ID"
            );
        } else {
            ensure!(
                new.is_none() && spec.visible,
                "Mount one visible terminal per click"
            );
            new = Some(id);
        }
    }
    owner.update_in(cx, |r, w, cx| -> Result<()> {
        if let Some(id) = new {
            let spec = &next[&id];
            if let Err(err) = mount(r, id, spec, pressed, w, cx) {
                r.model
                    .tx
                    .try_send(Input::Input(
                        spec.on_close.clone(),
                        Event::TerminalClosed(Err(format!("{err:#}"))),
                    ))
                    .map_err(|_| anyhow::anyhow!("Terminal event queue full"))?;
            }
        }
        let blurred = r.terminals.iter().any(|(id, (_, focus))| {
            !next.get(id).is_some_and(|s| s.visible) && focus.contains_focused(w, cx)
        });
        r.terminals.retain(|id, _| next.contains_key(id));
        let activated = next
            .iter()
            .find(|(id, s)| s.visible && !previous.get(id).is_some_and(|old| old.visible));
        if let Some((_, focus)) = activated.and_then(|(id, _)| r.terminals.get(id)) {
            w.focus(focus);
        } else if blurred {
            w.focus(&r.focus);
        }
        r.model.tree = tree;
        cx.notify();
        Ok(())
    })??;
    *previous = next;
    Ok(())
}
