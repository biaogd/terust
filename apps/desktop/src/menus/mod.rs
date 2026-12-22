//! App-wide commands are routed to the most recently active workspace. Editing
//! commands stay on the responder chain so a focused input always wins.
use crate::{NewLocalTerminal, NewWindow, Quit, Synchronization, workspace::Workspace};
use gpui::{
    AnyWindowHandle, App, Context, Entity, Global, KeyBinding, Menu, MenuItem, OsAction,
    PromptLevel, SystemMenuType, WeakEntity, Window, actions,
};
use gpui_component::input;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::prepare;
#[cfg(target_os = "macos")]
pub(crate) use mac::set_shortcut;

actions!(
    terust,
    [
        About,
        CheckUpdate,
        Vaults,
        Sftp,
        Settings,
        Hide,
        HideOthers,
        ShowAll,
        NewSerial,
        Find,
        FullScreen,
        SidePanel,
        Increase,
        Decrease,
        Reset,
        Minimize,
        MinimizeAll,
        Zoom,
        ZoomAll,
        BringAll,
        ShowMain,
        LearnMore
    ]
);

const SIZES: [&str; 3] = [
    "Increase terminal font size",
    "Decrease terminal font size",
    "Reset terminal font size to default",
];

fn menus() -> Vec<Menu> {
    use MenuItem as Item;
    vec![
        Menu {
            name: "Terust".into(),
            items: vec![
                Item::action("About Terust", About),
                Item::action("Check for Update", CheckUpdate),
                Item::separator(),
                Item::action("Vaults", Vaults),
                Item::action("SFTP", Sftp),
                Item::action("Settings", Settings),
                Item::separator(),
                Item::os_submenu("Services", SystemMenuType::Services),
                Item::separator(),
                Item::action("Hide Terust", Hide),
                Item::action("Hide Others", HideOthers),
                Item::action("Show All", ShowAll),
                Item::separator(),
                Item::action("Quit Terust", Quit),
            ],
        },
        Menu {
            name: "File".into(),
            items: vec![
                Item::action("New Local Terminal", NewLocalTerminal),
                Item::action("New Serial Connection", NewSerial),
            ],
        },
        Menu {
            name: "Edit".into(),
            items: vec![
                Item::os_action("Undo", input::Undo, OsAction::Undo),
                Item::os_action("Redo", input::Redo, OsAction::Redo),
                Item::separator(),
                Item::os_action("Cut", input::Cut, OsAction::Cut),
                Item::os_action("Copy", input::Copy, OsAction::Copy),
                Item::os_action("Paste", input::Paste, OsAction::Paste),
                Item::action("Delete", input::Delete),
                Item::os_action("Select All", input::SelectAll, OsAction::SelectAll),
                Item::separator(),
                Item::action("Find", Find),
            ],
        },
        Menu {
            name: "View".into(),
            items: vec![
                Item::action("Toggle Full Screen", FullScreen),
                Item::separator(),
                Item::action("Show terminal side-panel", SidePanel),
                Item::action(SIZES[0], Increase),
                Item::action(SIZES[1], Decrease),
                Item::action(SIZES[2], Reset),
            ],
        },
        Menu {
            name: "Window".into(),
            items: vec![
                Item::action("Minimize", Minimize),
                Item::action("Minimize All", MinimizeAll),
                Item::action("Zoom", Zoom),
                Item::action("Zoom All", ZoomAll),
                Item::separator(),
                Item::action("Bring All to Front", BringAll),
                Item::separator(),
                Item::action("Terust", ShowMain),
                Item::action("New Window", NewWindow),
            ],
        },
        Menu {
            name: "Help".into(),
            items: vec![Item::action("Learn More", LearnMore)],
        },
    ]
}

#[derive(Default)]
struct Windows {
    workspaces: Vec<(AnyWindowHandle, WeakEntity<Workspace>)>,
    terminal: bool,
}
impl Global for Windows {}

pub fn register(workspace: &Entity<Workspace>, w: &mut Window, cx: &mut App) {
    let handle = w.window_handle();
    cx.global_mut::<Windows>()
        .workspaces
        .push((handle, workspace.downgrade()));
    workspace.update(cx, |_, cx| {
        cx.observe_window_activation(w, move |_, w, cx| {
            if w.is_window_active() {
                let all = &mut cx.global_mut::<Windows>().workspaces;
                if let Some(i) = all.iter().position(|(h, _)| *h == handle) {
                    let active = all.remove(i);
                    all.push(active);
                }
                cx.notify();
            }
        })
        .detach();
        cx.on_release(move |_, cx| {
            cx.global_mut::<Windows>()
                .workspaces
                .retain(|(h, _)| *h != handle);
        })
        .detach();
    });
}

pub fn terminal_visible(visible: bool, w: &Window, cx: &mut App) {
    if w.is_window_active() && cx.has_global::<Windows>() {
        let state = cx.global_mut::<Windows>();
        if state.terminal != visible {
            state.terminal = visible;
            #[cfg(target_os = "macos")]
            mac::show_sizes(visible);
        }
    }
}

fn main_window(
    cx: &mut App,
    f: impl FnOnce(&mut Workspace, &mut Window, &mut Context<Workspace>) + 'static,
) {
    cx.defer(move |cx| {
        if cx.global::<Windows>().workspaces.is_empty() {
            cx.dispatch_action(&NewWindow);
        }
        if let Some((handle, view)) = cx.global::<Windows>().workspaces.last().cloned() {
            let _ = handle.update(cx, |_, w, cx| {
                w.activate_window();
                let _ = view.update(cx, |s, cx| f(s, w, cx));
            });
        }
    });
}

pub fn install(cx: &mut App) {
    cx.set_global(Windows::default());
    // Disable Root's focus traversal only for terminal input. Terminal::key
    // then uses the same encoder as the other keys sent to the session.
    cx.bind_keys([
        KeyBinding::new("tab", gpui::NoAction, Some("SessionInput")),
        KeyBinding::new("shift-tab", gpui::NoAction, Some("SessionInput")),
    ]);
    #[cfg(not(target_os = "macos"))]
    cx.bind_keys([
        KeyBinding::new("ctrl-,", Settings, None),
        KeyBinding::new("ctrl-=", Increase, Some("Terminal")),
        KeyBinding::new("ctrl-+", Increase, Some("Terminal")),
        KeyBinding::new("ctrl--", Decrease, Some("Terminal")),
        KeyBinding::new("ctrl-0", Reset, Some("Terminal")),
    ]);
    #[cfg(target_os = "macos")]
    cx.bind_keys([
        KeyBinding::new("cmd-,", Settings, None),
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("cmd-alt-h", HideOthers, None),
        KeyBinding::new("cmd-l", NewLocalTerminal, None),
        KeyBinding::new("cmd-alt-s", NewSerial, None),
        KeyBinding::new("cmd-f", Find, None),
        KeyBinding::new("ctrl-cmd-f", FullScreen, None),
        KeyBinding::new("cmd-.", SidePanel, None),
        KeyBinding::new("cmd-=", Increase, None),
        KeyBinding::new("cmd--", Decrease, None),
        KeyBinding::new("cmd-0", Reset, None),
        KeyBinding::new("cmd-m", Minimize, None),
        KeyBinding::new("cmd-alt-m", MinimizeAll, None),
        KeyBinding::new("cmd-a", input::SelectAll, Some("Terminal")),
        KeyBinding::new("cmd-c", input::Copy, Some("Terminal")),
        KeyBinding::new("cmd-v", input::Paste, Some("Terminal")),
    ]);
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.on_action(|_: &FullScreen, cx| {
        cx.defer(|cx| {
            if let Some(window) = cx.active_window() {
                let _ = window.update(cx, |_, w, _| w.toggle_fullscreen());
            }
        });
    });
    cx.on_action(|_: &Vaults, cx| main_window(cx, Workspace::show_vaults));
    cx.on_action(|_: &Sftp, cx| main_window(cx, Workspace::show_sftp));
    cx.on_action(|_: &ShowMain, cx| main_window(cx, |_, _, _| {}));
    cx.on_action(|_: &NewLocalTerminal, cx| main_window(cx, Workspace::open_local));
    cx.on_action(|_: &NewSerial, cx| main_window(cx, Workspace::open_serial));
    cx.on_action(|_: &Settings, cx| open_settings(cx, Workspace::settings_window));
    cx.on_action(|_: &Synchronization, cx| open_settings(cx, Workspace::sync_settings_window));
    cx.on_action(|_: &CheckUpdate, cx| crate::update::show(cx));
    cx.on_action(|_: &LearnMore, cx| open_help(cx));
    cx.set_menus(menus());
    #[cfg(target_os = "macos")]
    mac::configure();
    crate::workspace::refresh_shortcuts(cx);
}

fn open_settings(
    cx: &mut App,
    open: fn(Entity<Workspace>, &mut App) -> anyhow::Result<AnyWindowHandle>,
) {
    cx.defer(move |cx| {
        if let Some((_, workspace)) = cx.global::<Windows>().workspaces.last().cloned()
            && let Some(workspace) = workspace.upgrade()
            && let Err(err) = open(workspace, cx)
        {
            eprintln!("Could not open settings: {err}");
        }
    });
}

fn open_help(cx: &mut App) {
    main_window(cx, |_, w, cx| {
        #[cfg(not(target_os = "macos"))]
        let help = "Open Vaults to add an SSH host, then double-click it to connect. Use SFTP to browse files.\n\nOpen Settings with Ctrl+, and select Shortcuts to view or change key bindings. For encrypted sync, choose Settings → Sync.";
        #[cfg(target_os = "macos")]
        let help = concat!(
            "Open Vaults to add an SSH host, then double-click it to connect. ",
            "Use SFTP to browse files.\n\n",
            "⌘L    New local terminal\n⌥⌘S    New serial connection\n",
            "⌘F    Find\n⌘.    Toggle terminal side-panel\n",
            "⌘= / ⌘− / ⌘0    Change or reset text size\n⌘W    Close tab\n⌘,    Settings\n\n",
            "For encrypted sync, choose Settings → Sync."
        );
        let _answer = w.prompt(PromptLevel::Info, "Terust", Some(help), &["OK"], cx);
    });
}

pub(crate) fn update_activity(cx: &App) -> Vec<&'static str> {
    let mut busy = [false; 3];
    if let Some(windows) = cx.try_global::<Windows>() {
        for (_, workspace) in &windows.workspaces {
            if let Some(view) = workspace.upgrade() {
                for (flag, active) in busy.iter_mut().zip(view.read(cx).update_activity(cx)) {
                    *flag |= active;
                }
            }
        }
    }
    let mut activity: Vec<_> = ["terminal sessions", "SFTP transfers", "port forwarding"]
        .into_iter()
        .zip(busy)
        .filter_map(|(label, active)| active.then_some(label))
        .collect();
    if crate::agents::reports(cx)
        .iter()
        .any(|(_, r)| !r.jobs.is_empty() || !r.connections.is_empty())
    {
        activity.push("MCP jobs or connections");
    }
    activity
}

#[test]
fn app_menu_keeps_settings_without_a_separate_sync_action() {
    let menus = menus();
    let app = menus.iter().find(|menu| menu.name == "Terust").unwrap();
    let has_action = |id| {
        app.items.iter().any(|item| {
            matches!(item, MenuItem::Action { action, .. } if action.as_any().type_id() == id)
        })
    };
    assert!(has_action(std::any::TypeId::of::<Settings>()));
    assert!(!has_action(std::any::TypeId::of::<Synchronization>()));
}
