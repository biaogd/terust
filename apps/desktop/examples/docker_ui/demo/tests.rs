use super::*;
use crate::native::Renderer;
use gpui::{AppContext, Modifiers, TestAppContext, VisualTestContext, px, size};

fn press(demo: &mut Demo, action: Action) {
    demo.update(action, Event::Press(0., 0.))
}

#[test]
fn resource_links_filter_the_current_host() {
    let mut demo = Demo::default();
    press(&mut demo, Action::Pick(1));
    for (page, index, expected) in [(1, 0, vec![0, 6]), (2, 0, vec![2]), (3, 2, vec![5])] {
        press(&mut demo, Action::Page(page));
        press(&mut demo, Action::Related(index));
        assert_eq!(demo.page, 0);
        assert_eq!(demo.visible(), expected);
        assert_eq!(demo.selected, Some(expected[0]));
    }
    press(&mut demo, Action::Tab(Terminal));
    assert_eq!(demo.host, 0);
    press(&mut demo, Action::Tab(Docker));
    assert_eq!(demo.name(), "web-west");
}

#[test]
fn stop_needs_confirmation_and_only_changes_one_host() {
    let mut demo = Demo::default();
    let stop = Action::Menu(Popup::Confirm(0, Operation::Stop));
    press(&mut demo, Action::Filter(1));
    press(&mut demo, stop);
    demo.escape();
    press(&mut demo, Action::Confirm);
    assert!(demo.containers()[0].running);
    press(&mut demo, stop);
    press(&mut demo, Action::Confirm);
    assert!(!demo.containers()[0].running);
    assert_eq!(demo.selected, Some(1));
    assert!(demo.db[1][0].running);
    press(&mut demo, Action::Filter(2));
    assert_eq!(demo.visible(), vec![0, 6, 7]);
}

fn click(ui: &mut VisualTestContext, key: &'static str) {
    let p = ui.debug_bounds(key).expect(key).center();
    ui.simulate_click(p, Modifiers::default());
    ui.run_until_parked();
}

#[gpui::test]
fn native_entries_share_state_and_handle_input(cx: &mut TestAppContext) {
    cx.update(gpui_component::init);
    let mut owner = None;
    let window = cx.add_window(|w, cx| {
        let page = cx.new(|cx| Renderer::new(Demo::default(), cx));
        owner = Some(page.clone());
        gpui_component::Root::new(page, w, cx)
    });
    let owner = owner.unwrap();
    let mut ui = VisualTestContext::from_window(window.into(), cx);
    let screen = |ui: &mut VisualTestContext| ui.update(|_, cx| owner.read(cx).model.screen);
    ui.simulate_resize(size(px(1350.), px(844.)));
    ui.run_until_parked();
    click(&mut ui, "Tour(Hosts)");
    assert_eq!(screen(&mut ui), Hosts);
    click(&mut ui, "Manage(0)");
    assert_eq!(screen(&mut ui), Docker);
    click(&mut ui, "CopyId");
    let id = ui.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap());
    assert_eq!(id, "8f3a2c91b4de");
    click(&mut ui, "Navigate(Hosts)");
    click(&mut ui, "Layout");
    let card = ui.debug_bounds("Connect(1)").unwrap().center();
    ui.simulate_mouse_down(card, gpui::MouseButton::Right, Modifiers::default());
    ui.simulate_mouse_up(card, gpui::MouseButton::Right, Modifiers::default());
    ui.run_until_parked();
    click(&mut ui, "Menu(Host(1, true))");
    click(&mut ui, "Manage(1)");
    ui.update(|_, cx| assert_eq!(owner.read(cx).model.host, 1));
    click(&mut ui, "Menu(Choose)");
    click(&mut ui, "Pick(0)");
    click(&mut ui, "filter");
    ui.simulate_input("redis");
    ui.run_until_parked();
    ui.update(|_, cx| assert_eq!(owner.read(cx).model.visible(), vec![3]));
    click(&mut ui, "ShowDetail(Exec)");
    click(&mut ui, "command");
    ui.simulate_input("pwd");
    ui.simulate_keystrokes("enter");
    ui.run_until_parked();
    ui.update(|_, cx| {
        assert_eq!(
            owner.read(cx).model.containers()[3].history,
            ["/app # pwd", "/app"]
        )
    });
    click(&mut ui, "Tour(Terminal)");
    assert_eq!(screen(&mut ui), Terminal);
    click(&mut ui, "Menu(Actions(1))");
    click(&mut ui, "Menu(Confirm(1, Stop))");
    click(&mut ui, "Confirm");
    click(&mut ui, "Select(1, Overview)");
    assert_eq!(screen(&mut ui), Docker);
    assert!(ui.debug_bounds("Menu(Confirm(1, Start))").is_some());
    ui.simulate_resize(size(px(840.), px(590.)));
    ui.run_until_parked();
    click(&mut ui, "ShowDetail(Logs)");
    ui.update(|_, cx| assert_eq!(owner.read(cx).model.detail, Logs));
    click(&mut ui, "Tour(Settings)");
    click(&mut ui, "Pin");
    click(&mut ui, "Tour(Terminal)");
    ui.update(|_, cx| assert_eq!(owner.read(cx).model.panel, Panel::Plugins));
    click(&mut ui, "Show(Manager)");
    click(&mut ui, "Tour(Settings)");
    click(&mut ui, "Enable");
    ui.update(|_, cx| {
        let demo = &owner.read(cx).model;
        assert!(!demo.enabled);
        assert_eq!(demo.docker, None);
    });
    click(&mut ui, "Remove");
    click(&mut ui, "Confirm");
    click(&mut ui, "Install");
    click(&mut ui, "Manage(0)");
    assert_eq!(screen(&mut ui), Docker);
}
