use super::{Gallery, Local, Root, native};
use gpui::{AppContext, Modifiers, MouseButton, TestAppContext, VisualTestContext, px, size};

fn click(w: &mut VisualTestContext, selector: &'static str) {
    let p = w.debug_bounds(selector).expect(selector).center();
    w.simulate_click(p, Modifiers::default());
    w.run_until_parked();
}

#[gpui::test]
fn interactive_gallery(cx: &mut TestAppContext) {
    cx.update(gpui_component::init);
    let mut owner = None;
    let window = cx.add_window(|w, cx| {
        let page = cx.new(|cx| native::Renderer::new(Local(Gallery::default()), cx));
        owner = Some(page.clone());
        Root::new(page, w, cx)
    });
    let owner = owner.unwrap();
    let mut w = VisualTestContext::from_window(window.into(), cx);
    w.simulate_resize(size(px(1130.), px(760.)));
    w.run_until_parked();
    click(&mut w, "Auto");
    click(&mut w, "Verify");
    click(&mut w, "Method(true)");
    w.update(|_, cx| {
        let m = &owner.read(cx).model.0;
        assert!(!m.auto && !m.verify && m.password);
    });
    click(&mut w, "region");
    click(&mut w, "Region(1)");
    w.update(|_, cx| assert_eq!(owner.read(cx).model.0.region, 1));
    click(&mut w, "region");
    w.simulate_keystrokes("escape");
    w.run_until_parked();
    w.update(|_, cx| assert!(owner.read(cx).popup.is_none()));
    click(&mut w, "port");
    w.simulate_input("x");
    w.run_until_parked();
    w.update(|_, cx| assert_eq!(owner.read(cx).model.0.port, "22"));
    click(&mut w, "notes");
    w.simulate_keystrokes("enter");
    w.simulate_input("test");
    w.run_until_parked();
    w.update(|_, cx| {
        let m = &owner.read(cx).model.0;
        assert!(
            m.notes.contains('\n'),
            "notes {:?} port {:?}",
            m.notes,
            m.port
        )
    });
    click(&mut w, "Reset");
    click(&mut w, "Cancel");
    click(&mut w, "Reset");
    click(&mut w, "Confirm");
    w.update(|_, cx| assert!(owner.read(cx).model.0.auto));
    click(&mut w, "Theme");
    click(&mut w, "Page(Data)");
    assert!(w.debug_bounds("Select(99)").is_none());
    let handle = "resize-worker-table-1";
    let start = w.debug_bounds(handle).expect("Column grip").center();
    let modifiers = Modifiers::default();
    w.simulate_mouse_down(start, MouseButton::Left, modifiers);
    let end = gpui::point(start.x - px(40.), start.y);
    for dx in [7., 15., 30., 40.] {
        w.simulate_mouse_move(
            gpui::point(start.x - px(dx), start.y),
            MouseButton::Left,
            modifiers,
        );
        w.run_until_parked();
    }
    w.simulate_mouse_up(end, MouseButton::Left, modifiers);
    w.run_until_parked();
    let moved = w.debug_bounds(handle).unwrap().center();
    assert!(
        moved.x < start.x - px(20.),
        "handle did not move {start:?} {moved:?}"
    );
    let header = w.debug_bounds("heading-worker-table-1").unwrap();
    let cell = w.debug_bounds("cell-worker-table-1").unwrap();
    assert_eq!(header.origin.x, cell.origin.x);
    assert_eq!(header.size.width, cell.size.width);
    assert!(cell.size.width > px(170.));
    click(&mut w, "Select(2)");
    w.update(|_, cx| assert_eq!(owner.read(cx).model.0.selected, 2));
    click(&mut w, "Sort");
    click(&mut w, "Select(239)");
    click(&mut w, "Offset(100)");
    click(&mut w, "worker-filter");
    w.simulate_input("missing");
    w.run_until_parked();
    w.update(|_, cx| assert_eq!(owner.read(cx).model.0.query, "missing"));
    click(&mut w, "Page(Layout)");
    click(&mut w, "Folder");
    w.update(|_, cx| assert!(!owner.read(cx).model.0.expanded));
    click(&mut w, "Folder");
    click(&mut w, "File(1)");
    click(&mut w, "Page(Feedback)");
    let p = w.debug_bounds("context").unwrap().center();
    w.simulate_mouse_down(p, MouseButton::Right, Modifiers::default());
    w.simulate_mouse_up(p, MouseButton::Right, Modifiers::default());
    w.run_until_parked();
    w.update(|_, cx| assert_eq!(owner.read(cx).popup.as_ref().unwrap().0, "context"));
    w.simulate_keystrokes("escape");
    click(&mut w, "Loading");
    click(&mut w, "Loading");
    click(&mut w, "More");
    click(&mut w, "Notify");
    click(&mut w, "Dismiss");
}

#[cfg(feature = "plugins")]
#[gpui::test]
#[ignore = "build terust-ui-gallery for wasm32-unknown-unknown first"]
fn wasm_gallery(cx: &mut TestAppContext) {
    use super::{
        ui::{Kind, Node, Program, Size},
        wasm::Wasm,
    };
    fn find(n: &Node<Vec<u8>>, s: &str) -> Option<String> {
        if let Some(a) = &n.press
            && n.children
                .iter()
                .any(|child| matches!(&child.kind,Kind::Text(t) if t==s))
        {
            return Some(format!("{a:?}"));
        }
        n.children.iter().find_map(|child| find(child, s))
    }
    let guest = Wasm::load().unwrap();
    cx.update(gpui_component::init);
    let mut owner = None;
    let window = cx.add_window(|w, cx| {
        let page = cx.new(|cx| native::Renderer::new(guest, cx));
        owner = Some(page.clone());
        Root::new(page, w, cx)
    });
    let owner = owner.unwrap();
    let mut w = VisualTestContext::from_window(window.into(), cx);
    w.simulate_resize(size(px(1130.), px(760.)));
    w.run_until_parked();
    let click_label = |w: &mut VisualTestContext, s: &str| {
        let key = w
            .update(|_, cx| {
                find(
                    &owner.read(cx).model.view(Size {
                        width: 1130.,
                        height: 760.,
                    }),
                    s,
                )
            })
            .expect(s);
        click(w, key.leak())
    };
    click(&mut w, "region");
    click_label(&mut w, "Europe West");
    click_label(&mut w, "Data table");
    click_label(&mut w, "worker-003");
    click_label(&mut w, "Name");
    click_label(&mut w, "worker-239");
    click_label(&mut w, "Next");
    click_label(&mut w, "Split view");
    click_label(&mut w, "compose.yaml");
    click_label(&mut w, "Feedback");
    click_label(&mut w, "Confirm reset");
    click_label(&mut w, "Cancel");
    click_label(&mut w, "Form controls");
    assert!(w.debug_bounds("host").is_some());
}
