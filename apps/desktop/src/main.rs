#![cfg_attr(windows, windows_subsystem = "windows")]

mod agents;
mod hosts;
mod icons;
mod menus;
#[cfg(all(test, any(target_os = "macos", target_os = "linux")))]
#[path = "../tests/support/openssh.rs"]
mod openssh;
#[cfg(feature = "plugins")]
mod plugins;
mod preferences;
mod snippets;
mod sync;
mod terminal;
mod theme;
mod ui;
mod update;
mod workspace;
use anyhow::Result;
use gpui::*;
use gpui_component::Root;
use hosts::HostsPage;
use std::sync::Arc;
use terust_platform as paths;
use terust_ssh::SshClient;
use terust_vault::Vault;
use workspace::Workspace;

actions!(terust, [NewWindow, NewLocalTerminal, Synchronization, Quit]);

fn main() -> Result<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args
        .first()
        .is_some_and(|arg| matches!(arg.as_str(), "mcp" | "hosts" | "exec" | "snippet"))
    {
        let path = paths::vault_path()?;
        anyhow::ensure!(path.is_file(), "Configure MCP in Terust Settings first.");
        let mut runtime = tokio::runtime::Builder::new_multi_thread();
        let runtime = runtime.enable_all().worker_threads(2).build()?;
        let result = runtime.block_on(terust_mcp::run(&path, args));
        runtime.shutdown_timeout(std::time::Duration::from_secs(1));
        return result;
    }
    // A headless GPUI platform has no windows. Reject a desktop launch before
    // locking or migrating a vault, while keeping CLI and MCP usable over SSH.
    #[cfg(target_os = "linux")]
    anyhow::ensure!(
        gpui::guess_compositor() != "Headless",
        "Terust Desktop needs a Wayland or X11 display."
    );
    #[cfg(target_os = "macos")]
    menus::prepare();
    let database = paths::vault_path()?;
    let _desktop_lock = paths::desktop_lock(&database)?;
    let vault = Vault::open(&database)?;
    let runtime = tokio::runtime::Runtime::new()?;
    let executor = runtime.handle().clone();
    let app = Application::new().with_assets(icons::Icons);
    #[cfg(target_os = "macos")]
    let install_notifications = agents::approval::notifications::prepare();
    let (links, mut incoming) = tokio::sync::mpsc::channel(1);
    app.on_open_urls(move |urls| {
        if let Some(link) = urls
            .into_iter()
            .find(|s| s.starts_with("terust://host/") && s.len() <= 64)
        {
            let _ = links.try_send(link);
        }
    });
    app.run(move |cx| {
        gpui_component::init(cx);
        hosts::init(cx);
        sync::install(vault.clone(), cx);
        preferences::install(vault.clone(), cx);
        terminal::network::install(&executor, cx);
        agents::install(vault.clone(), &database, executor.clone(), cx);
        #[cfg(target_os = "macos")]
        install_notifications(cx);
        #[cfg(target_os = "macos")]
        cx.bind_keys([
            KeyBinding::new("cmd-n", NewWindow, None),
            KeyBinding::new("cmd-q", Quit, None),
        ]);
        #[cfg(not(target_os = "macos"))]
        cx.bind_keys([KeyBinding::new("ctrl-shift-n", NewWindow, None)]);
        cx.on_action({
            let vault = vault.clone();
            let executor = executor.clone();
            move |_: &NewWindow, cx| {
                if let Err(error) = open_window(
                    vault.clone(),
                    executor.clone(),
                    WindowStart::Sessions(Vec::new()),
                    cx,
                ) {
                    eprintln!("Could not open Terust window: {error:#}");
                }
            }
        });
        cx.on_action(|_: &Quit, cx| cx.quit());
        menus::install(cx);
        update::start(cx);
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let start = incoming
            .try_recv()
            .map(WindowStart::Review)
            .unwrap_or(WindowStart::Restore);
        open_window(vault.clone(), executor.clone(), start, cx).expect("Opening Terust window");
        // An external URL may display a host for review, never start a login.
        cx.spawn(async move |cx| {
            while let Some(link) = incoming.recv().await {
                if cx
                    .update(|cx| {
                        if let Err(e) = open_window(
                            vault.clone(),
                            executor.clone(),
                            WindowStart::Review(link),
                            cx,
                        ) {
                            eprintln!("Could not open host link: {e:#}");
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        cx.activate(true);
    });
    Ok(())
}

enum WindowStart {
    Restore,
    Sessions(Vec<hosts::OpenSession>),
    Review(String),
}

fn open_window(
    vault: Vault,
    executor: tokio::runtime::Handle,
    start: WindowStart,
    cx: &mut App,
) -> Result<()> {
    let vault_access = Arc::new(vault.clone());
    let ssh = SshClient::new(executor, vault_access.clone()).with_private_keys(vault_access);
    let hosts = vault.hosts()?;
    let groups = vault.host_groups()?;
    let bounds = Bounds::centered(None, size(px(1280.), px(800.)), cx);
    cx.open_window(
        WindowOptions {
            // AppKit otherwise consumes clicks across the transparent titlebar
            // before GPUI sees the tabs. Only blank areas initiate a drag.
            is_movable: !cfg!(target_os = "macos"),
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            #[cfg(target_os = "linux")]
            app_id: Some("dev.terust.desktop".into()),
            window_min_size: Some(size(px(740.), px(510.))),
            titlebar: Some(TitlebarOptions {
                title: Some("Terust".into()),
                appears_transparent: cfg!(target_os = "macos"),
                traffic_light_position: cfg!(target_os = "macos")
                    .then_some(point(px(16.), px(15.))),
            }),
            ..Default::default()
        },
        move |w, cx| {
            let page = cx.new(|cx| HostsPage::new(vault.clone(), hosts, groups, w, cx));
            sync::register(&page, cx);
            let workspace = cx.new(|cx| Workspace::new(page.clone(), ssh, w, cx));
            menus::register(&workspace, w, cx);
            match start {
                WindowStart::Restore => {
                    workspace.update(cx, |workspace, cx| workspace.restore_layout(vault, w, cx))
                }
                WindowStart::Sessions(requests) => {
                    for request in requests {
                        workspace.update(cx, |ws, cx| ws.open(&request, w, cx));
                    }
                }
                WindowStart::Review(link) => {
                    page.update(cx, |page, cx| page.review_link(&link, w, cx))
                }
            }
            cx.new(|cx| Root::new(workspace, w, cx))
        },
    )?;
    Ok(())
}
