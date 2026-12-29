use super::{Access, report, target};
use crate::ui::{
    col, row,
    settings_controls::{CARD_GAP, button, primary},
};
use anyhow::{Context as _, Result, ensure};
use gpui::{prelude::*, *};
use std::{collections::HashMap, rc::Rc};
use terust_plugin_runtime::registry::{Installed, Manifest, Package, Registry};
use terust_ssh::ShellLease;

pub(super) struct Catalog {
    pub registry: Registry,
    pub shortcuts: Vec<Installed>,
    windows: HashMap<String, (async_channel::Sender<()>, async_channel::Receiver<()>)>,
}
impl Global for Catalog {}

#[cfg(feature = "bundled-plugins")]
fn bundled_registry(mut registry: Registry) -> Result<Registry> {
    use terust_plugin_runtime::registry::BundledPlugin;
    let packages: Vec<BundledPlugin> = serde_json::from_str(include_str!(
        "../../../../target/quickjs/bundled-plugins.json"
    ))?;
    registry.sync_bundled(&packages)?;
    Ok(registry)
}

impl Catalog {
    pub fn init(cx: &mut App) -> Result<()> {
        if !cx.has_global::<Self>() {
            #[cfg(test)]
            let path = std::path::PathBuf::from(":memory:");
            #[cfg(not(test))]
            let path = terust_platform::vault_path()?.with_file_name("plugins.sqlite3");
            let registry = Registry::open(&path)?;
            #[cfg(feature = "bundled-plugins")]
            let registry = bundled_registry(registry)?;
            let shortcuts = Self::shortcuts(&registry)?;
            cx.set_global(Self {
                registry,
                shortcuts,
                windows: HashMap::new(),
            });
        }
        Ok(())
    }
    fn shortcuts(registry: &Registry) -> Result<Vec<Installed>> {
        Ok(registry
            .list()?
            .into_iter()
            .filter(|p| p.enabled && p.info.toolbar)
            .collect())
    }
    fn access(&mut self, lease: ShellLease, p: Installed) -> Result<(Access, Vec<u8>)> {
        ensure!(p.enabled, "Enable this plugin in Plugins first.");
        let target = target(&lease)?;
        let module = self
            .registry
            .module(&p)
            .context("Plugin changed or disabled")?;
        let revoked = self
            .windows
            .entry(p.info.id.clone())
            .or_insert_with(|| async_channel::bounded(1))
            .1
            .clone();
        Ok((
            Access {
                lease,
                target,
                plugin: Rc::new(p),
                revoked,
            },
            module,
        ))
    }
    fn changed(&mut self, id: &str) -> Result<()> {
        if let Some(group) = self.windows.remove(id) {
            group.0.close();
        }
        self.shortcuts = Self::shortcuts(&self.registry)?;
        Ok(())
    }
}
pub(super) fn open(lease: ShellLease, cx: &mut App) -> Result<()> {
    Catalog::init(cx)?;
    let target = target(&lease)?;
    let bounds = Bounds::centered(None, size(px(780.), px(540.)), cx);
    cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(680.), px(400.))),
            titlebar: Some(TitlebarOptions {
                title: Some("Terust · Plugins".into()),
                ..Default::default()
            }),
            ..Default::default()
        },
        move |_, cx| cx.new(|cx| Manager::new(Some((lease, target)), cx)),
    )?;
    Ok(())
}
pub(crate) fn settings_panel(cx: &mut App) -> Result<AnyView> {
    Catalog::init(cx)?;
    Ok(cx.new(|cx| Manager::new(None, cx)).into())
}

struct Manager {
    session: Option<(ShellLease, String)>,
}
impl Manager {
    fn new(session: Option<(ShellLease, String)>, cx: &mut Context<Self>) -> Self {
        cx.observe_global::<Catalog>(|_, cx| cx.notify()).detach();
        Self { session }
    }
}
fn permissions(m: &Manifest) -> String {
    if m.permissions.is_empty() {
        "No host permissions".into()
    } else {
        m.permissions.join("  ·  ")
    }
}
fn describe(m: &Manifest) -> String {
    format!(
        "{}  ·  {}  ·  v{}\n\n{}",
        m.name,
        m.id,
        m.version,
        permissions(m)
    )
}
async fn install(cx: &mut AsyncWindowContext) -> Result<()> {
    let paths = cx
        .update(|_, cx| {
            cx.prompt_for_paths(PathPromptOptions {
                files: false,
                directories: true,
                multiple: false,
                prompt: Some("Choose plugin folder".into()),
            })
        })?
        .await??;
    let Some(dir) = paths.and_then(|v| v.into_iter().next()) else {
        return Ok(());
    };
    install_from(dir, cx).await
}
pub(super) async fn install_from(
    dir: std::path::PathBuf,
    cx: &mut AsyncWindowContext,
) -> Result<()> {
    let package = cx
        .background_executor()
        .spawn(async move { Package::read(&dir) })
        .await?;
    let m = package.manifest();
    let id = m.id.clone();
    let previous = cx
        .update(|_, cx| cx.global::<Catalog>().registry.list())??
        .into_iter()
        .find(|p| p.info.id == id);
    let action = if let Some(old) = &previous {
        ensure!(
            m.version.cmp_precedence(&old.info.version).is_gt(),
            "Install a version newer than {}",
            old.info.version
        );
        "Upgrade"
    } else {
        "Install"
    };
    let body = format!(
        "{}\n\nOnly install code you trust. Packages are unsigned. Opening this plugin grants the listed permissions on the current session. Declared SSH commands run without further prompts. Upgrades retain private data.",
        describe(m)
    );
    let answer = cx.update(|w, cx| {
        w.prompt(
            PromptLevel::Warning,
            &format!("{action} plugin?"),
            Some(&body),
            &["Cancel", action],
            cx,
        )
    })?;
    if answer.await == Ok(1) {
        cx.update(|_, cx| -> Result<()> {
            let catalog = cx.global_mut::<Catalog>();
            ensure!(
                catalog
                    .registry
                    .list()?
                    .into_iter()
                    .find(|p| p.info.id == id)
                    == previous,
                "Plugin changed, review again"
            );
            catalog.registry.install(package)?;
            catalog.changed(&id)
        })??;
    }
    Ok(())
}
#[derive(Clone)]
enum Action {
    Open(ShellLease),
    Toggle,
    Uninstall,
}

async fn manage(p: Installed, action: Action, cx: &mut AsyncWindowContext) -> Result<()> {
    match action {
        Action::Open(lease) => {
            cx.update(|_, cx| {
                let (access, module) = cx.global_mut::<Catalog>().access(lease, p)?;
                super::open(access, module, cx)
            })??;
        }
        Action::Uninstall => {
            let answer = cx.update(|w, cx| {
                w.prompt(
                    PromptLevel::Warning,
                    &format!("Uninstall {}?", p.info.id),
                    Some("This also removes the plugin’s private data."),
                    &["Cancel", "Uninstall"],
                    cx,
                )
            })?;
            if answer.await == Ok(1) {
                cx.update(|_, cx| -> Result<()> {
                    let catalog = cx.global_mut::<Catalog>();
                    catalog.registry.uninstall(&p)?;
                    catalog.changed(&p.info.id)
                })??;
            }
        }
        Action::Toggle => cx.update(|_, cx| -> Result<()> {
            let catalog = cx.global_mut::<Catalog>();
            catalog.registry.set_enabled(&p, !p.enabled)?;
            catalog.changed(&p.info.id)
        })??,
    }
    Ok(())
}

pub(super) fn launch(lease: ShellLease, item: Installed, w: &mut Window, cx: &mut App) {
    w.spawn(cx, async move |cx| {
        let result = manage(item, Action::Open(lease), cx).await;
        let _ = cx.update(|w, cx| report(result, w, cx));
    })
    .detach();
}

fn action_button(item: &Installed, action: Action) -> Stateful<Div> {
    let label = match action {
        Action::Open(_) => "Open",
        Action::Toggle if item.enabled => "Disable",
        Action::Toggle => "Enable",
        Action::Uninstall => "Uninstall",
    };
    let key = format!("{}-{label}", item.info.id);
    let control = if matches!(action, Action::Open(_)) {
        primary(key, label)
    } else {
        button(key, label)
    };
    let item = item.clone();
    control.on_click(move |_, w, cx| {
        let item = item.clone();
        let action = action.clone();
        w.spawn(cx, async move |cx| {
            let result = manage(item, action, cx).await;
            let _ = cx.update(|w, cx| report(result, w, cx));
        })
        .detach();
    })
}

impl Render for Manager {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = crate::theme::palette();
        let description = match &self.session {
            Some((_, target)) => format!("SSH  ·  {target}"),
            None => {
                "Open plugins from a connected SSH terminal. Enabled plugins use their listed permissions without further prompts.".into()
            }
        };
        let install_button = primary("install", "Install or upgrade…").on_click(|_, w, cx| {
            w.spawn(cx, async move |cx| {
                let result = install(cx).await;
                let _ = cx.update(|w, cx| report(result, w, cx));
            })
            .detach();
        });
        let mut list = col()
            .w_full()
            .flex_none()
            .gap(px(CARD_GAP))
            .items_center()
            .child(
                p.card()
                    .gap_3()
                    .child(
                        row()
                            .justify_between()
                            .child(p.heading("Plugins"))
                            .child(install_button),
                    )
                    .child(p.note(description).whitespace_normal()),
            );
        match cx.global::<Catalog>().registry.list() {
            Err(e) => list = list.child(p.note(e.to_string()).text_color(rgb(p.error))),
            Ok(packages) if packages.is_empty() => {
                list = list.child(
                    p.card()
                        .debug_selector(|| "plugins-empty".into())
                        .gap_2()
                        .child(p.heading("No plugins installed"))
                        .child(p.note(if cfg!(feature = "quickjs") {
                            "Choose a folder containing plugin.toml and plugin.wasm or plugin.js."
                        } else {
                            "Choose a folder containing plugin.toml and plugin.wasm."
                        })),
                );
            }
            Ok(packages) => {
                for item in packages {
                    let state = if item.enabled { "Enabled" } else { "Disabled" };
                    let origin = if item.info.toolbar {
                        "SSH toolbar"
                    } else {
                        "Local"
                    };
                    let info = &item.info;
                    let mut actions = row().gap_2().flex_none();
                    if item.enabled
                        && let Some((lease, _)) = &self.session
                    {
                        actions = actions.child(action_button(&item, Action::Open(lease.clone())));
                    }
                    actions = actions.child(action_button(&item, Action::Toggle));
                    actions = actions.child(action_button(&item, Action::Uninstall));
                    list =
                        list.child(
                            p.card()
                                .gap_3()
                                .child(
                                    row()
                                        .gap_3()
                                        .child(
                                            col()
                                                .min_w_0()
                                                .flex_1()
                                                .gap_1()
                                                .child(
                                                    div()
                                                        .font_weight(FontWeight::BOLD)
                                                        .child(info.name.clone())
                                                        .truncate(),
                                                )
                                                .child(
                                                    p.note(format!(
                                                        "{}  ·  v{}  ·  {origin}",
                                                        info.id, info.version
                                                    ))
                                                    .whitespace_normal(),
                                                ),
                                        )
                                        .child(actions),
                                )
                                .child(
                                    row()
                                        .gap_2()
                                        .child(div().size(px(7.)).rounded_full().bg(rgb(
                                            if item.enabled { p.success } else { p.disabled },
                                        )))
                                        .child(p.note(state)),
                                )
                                .child(p.note(permissions(info)).whitespace_normal()),
                        );
                }
            }
        }
        if self.session.is_some() {
            div()
                .id("installed")
                .size_full()
                .overflow_y_scroll()
                .p_6()
                .bg(rgb(p.canvas))
                .text_color(rgb(p.ink))
                .text_size(px(14.))
                .child(list)
                .into_any_element()
        } else {
            list.into_any_element()
        }
    }
}
