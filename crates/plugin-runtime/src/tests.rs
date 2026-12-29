use super::*;
use terust_plugin_sdk::{patch::diff, ui::*};

#[test]
fn interrupt_wasm_start_before_the_first_event() {
    // (module (func $spin (loop br 0)) (start $spin))
    let spin = b"\0asm\x01\0\0\0\x01\x04\x01\x60\0\0\x03\x02\x01\0\x08\x01\0\x0a\x09\x01\x07\0\x03\x40\x0c\0\x0b\x0b";
    let err = Guest::load(spin).err().expect("unbounded start function");
    assert!(
        format!("{err:#}").contains("timed out after 1 second"),
        "{err:#}"
    );
}

#[test]
fn reuse_only_identical_wasm_and_reject_unknown_imports() {
    let empty = b"\0asm\x01\0\0\0";
    let first = modules::load(empty).unwrap();
    let reopened = modules::load(empty).unwrap();
    assert!(wasmtime::Module::same(&first, &reopened));
    // A second valid module with an imported () -> () function called x.y.
    let other = b"\0asm\x01\0\0\0\x01\x04\x01\x60\0\0\x02\x07\x01\x01x\x01y\0\0";
    let changed = modules::load(other).unwrap();
    assert!(!wasmtime::Module::same(&first, &changed));
    let error = Guest::load(other)
        .err()
        .expect("must reject foreign imports");
    assert!(error.to_string().contains("import"));
}

fn full<A: serde::Serialize + PartialEq>(tree: &Node<A>) -> Tree {
    apply(&mut None, diff(None, tree)).unwrap().unwrap()
}

#[test]
fn terminal_nodes_are_unique_leaves_and_validate_atomically() {
    let options = terust_plugin_sdk::host::TerminalOptions {
        title: "Stats".into(),
        command: "top".into(),
    };
    let pane = terminal(17, options, true, 1u8).flex();
    let tree = stretch_row([text("Side panel"), pane.clone()]);
    let original = Some(full(&tree));
    let mut cache = original.clone();
    for invalid in [
        row([pane.clone(), pane.clone()]),
        pane.clone().child(text("overlay")),
        pane.clone().click(2),
        terust_plugin_sdk::components::vertical_split("s", f32::NAN, 1., 1., text(""), pane),
    ] {
        assert!(apply(&mut cache, diff(Some(&tree), &invalid)).is_err());
        assert_eq!(cache, original);
    }
}

#[test]
fn native_indicators_and_layout_validate_before_replacing_the_tree() {
    let tree = col([
        gauge(0.5, 1, 0).child(text("50%")),
        donut(vec![0.4, 0.6], vec![1, 2], 0),
        heatmap(2, vec![Some(0.), None, Some(1.)], 1, 2),
        constraints((10., 100.), (0., 200.), text("Label")),
        menu_row([text("Keep open")], 1u8),
    ]);
    let original = Some(full(&tree));
    let mut cache = original.clone();
    for invalid in [
        gauge(f32::NAN, 1, 0),
        gauge(0.1, 1, 0).child(text("A")).child(text("B")),
        donut(vec![0.6, 0.6], vec![1, 2], 0),
        donut(vec![0.5], vec![], 0),
        heatmap(0, vec![None], 0, 1),
        heatmap(12, vec![None; 4097], 0, 1),
        heatmap(12, vec![Some(-1.)], 0, 1),
        constraints((200., 10.), (0., 200.), text("Label")),
        Node::new(Kind::MenuRow),
    ] {
        assert!(apply(&mut cache, diff(Some(&tree), &invalid)).is_err());
        assert_eq!(cache, original);
    }
}

#[test]
fn chart_options_are_bounded_and_updates_are_atomic() {
    let data = Plot {
        colors: vec![0xffffff],
        points: vec![Sample {
            id: 1,
            x: 0.5,
            values: vec![Some(0.5)],
            label: "one".into(),
            gap: false,
        }],
        selected: None,
    };
    let options = ChartOptions {
        variant: ChartVariant::Bar,
        grid: 2,
        reference: Some(0.8),
        show_latest: false,
    };
    let tree = chart(data.clone(), options, 1u8);
    let mut duplicate = data.clone();
    duplicate.points.push(Sample {
        id: 2,
        ..data.points[0].clone()
    });
    let original = Some(full(&tree));
    let mut cache = original.clone();
    for invalid in [
        chart(
            data.clone(),
            ChartOptions {
                grid: 255,
                ..options
            },
            1,
        ),
        chart(
            data,
            ChartOptions {
                reference: Some(f32::NAN),
                ..options
            },
            1,
        ),
        chart(duplicate, options, 1),
        sparkline(vec![1.2], ChartVariant::Step, 0),
        sparkline(vec![0.; 1025], ChartVariant::Bar, 0),
    ] {
        assert!(apply(&mut cache, diff(Some(&tree), &invalid)).is_err());
        assert_eq!(cache, original);
    }
}

#[test]
fn plot_inputs_are_bounded_and_atomic() {
    let sample = Sample {
        id: 1,
        x: 0.25,
        values: vec![Some(0.75), None],
        label: "first".into(),
        gap: false,
    };
    let valid = Plot {
        colors: vec![0x123456, 0xabcdef],
        points: vec![sample.clone()],
        selected: Some(1),
    };
    let tree = plot(valid.clone(), 1u8);
    let original = Some(full(&tree));
    let mut cache = original.clone();
    for points in [
        vec![sample.clone(), sample.clone()],
        vec![Sample {
            x: f32::NAN,
            ..sample.clone()
        }],
        vec![Sample {
            values: vec![None],
            ..sample.clone()
        }],
        vec![Sample {
            values: vec![None, Some(1.1)],
            ..sample.clone()
        }],
        vec![Sample {
            label: "x".repeat(161),
            ..sample.clone()
        }],
    ] {
        let invalid = plot(
            Plot {
                points,
                ..valid.clone()
            },
            1u8,
        );
        assert!(apply(&mut cache, diff(Some(&tree), &invalid)).is_err());
        assert_eq!(cache, original);
    }
}

#[test]
fn validate_native_controls_before_rendering() {
    use terust_plugin_sdk::components::{DARK, popup, split_pane, virtual_list};
    let valid = DARK.field("memo", "first\nsecond", "", FieldMode::Multiline, 0u8);
    let mut cache = Some(full(&valid));
    let original = cache.clone();
    let mut missing_menu = popup("dropdown", text("open"), text("menu"), false);
    missing_menu.children.pop();
    for bad in [
        missing_menu,
        virtual_list("workers", f32::NAN),
        split_pane("pane", 420., 100.0..300.0, col([]), col([])),
        DARK.field("port", "-5", "", FieldMode::Digits, 1),
        DARK.field("name", "first\nsecond", "", FieldMode::Line, 1),
        DARK.progress(f32::NAN),
        text("hint").tooltip("x".repeat(513)),
    ] {
        assert!(apply(&mut cache, diff(Some(&valid), &bad)).is_err());
        assert_eq!(cache, original);
    }
}

#[test]
fn patches_preserve_snapshots_and_share_unchanged_branches() {
    let before = col([text("title"), row([text("1").click(1), text("2")])]);
    let after = col([
        text("title"),
        row([
            text("1").click(2),
            input("field", "a", "hint", 3),
            text("3"),
        ]),
    ]);
    let mut cache = Some(full(&before));
    let original = cache.clone().unwrap();
    let patches = diff(Some(&before), &after);
    assert_eq!(patches.len(), 4);
    let updated = apply(&mut cache, patches).unwrap().unwrap();
    assert_eq!(updated, full(&after));
    assert_eq!(original, full(&before));
    assert!(Arc::ptr_eq(&original.children[0], &updated.children[0]));
    assert!(
        apply(&mut cache, diff(Some(&after), &after))
            .unwrap()
            .is_none()
    );
    assert_eq!(
        apply(&mut cache, diff(Some(&after), &before))
            .unwrap()
            .unwrap(),
        original
    );
}

#[test]
fn keyed_rows_move_without_retransmitting_their_contents() {
    let row = |id: &str| col([text(id).click(id.to_owned())]).key(id);
    let before = col([row("a"), row("b"), row("c")]);
    let sorted = col([row("c"), row("b"), row("a")]);
    let original = full(&before);
    let mut cache = Some(original.clone());
    let patches = diff(Some(&before), &sorted);
    assert_eq!(patches.len(), 1);
    assert_eq!(patches[0].order, [Some(2), Some(1), Some(0)]);
    let result = apply(&mut cache, patches).unwrap().unwrap();
    assert_eq!(result, full(&sorted));
    assert!(Arc::ptr_eq(&result.children[0], &original.children[2]));
    let inserted = col([row("d"), row("c"), row("b"), row("a")]);
    let patches = diff(Some(&sorted), &inserted);
    assert_eq!(patches.len(), 3);
    let result = apply(&mut cache, patches).unwrap().unwrap();
    assert_eq!(result, full(&inserted));
    assert!(Arc::ptr_eq(&result.children[1], &original.children[2]));
    let changed = col([
        row("b"),
        col([text("edited").click("new".to_string())]).key("a"),
    ]);
    let result = apply(&mut cache, diff(Some(&inserted), &changed))
        .unwrap()
        .unwrap();
    assert_eq!(result, full(&changed));
    assert!(Arc::ptr_eq(&result.children[0], &original.children[1]));
}

#[test]
fn duplicate_or_missing_keys_use_positional_diff() {
    let before = col([text::<u8>("a").key("a"), text("b").key("b")]);
    for after in [
        col([text("b").key("b"), text("c").key("b")]),
        col([text("b").key("b"), text("c")]),
    ] {
        for (old, new) in [(&before, &after), (&after, &before)] {
            let changes = diff(Some(old), new);
            assert!(changes.iter().all(|p| p.order.is_empty()));
            let mut cache = Some(full(old));
            assert_eq!(apply(&mut cache, changes).unwrap().unwrap(), full(new));
        }
    }
}

#[test]
fn invalid_moves_cannot_duplicate_or_drop_content_silently() {
    let before = col([text::<u8>("a").key("a"), text("b").key("b")]);
    let after = col([text("b").key("b"), text("a").key("a")]);
    let original = Some(full(&before));
    let mut cache = original.clone();
    for order in [
        vec![Some(0), Some(0)],
        vec![Some(2), Some(0)],
        vec![None, Some(1)],
        vec![Some(1)],
    ] {
        let mut changes = diff(Some(&before), &after);
        changes[0].order = order;
        assert!(apply(&mut cache, changes).is_err());
        assert_eq!(cache, original);
    }
}

#[test]
fn malformed_updates_never_commit_a_partial_tree() {
    let tree = row::<u8>([text("safe"), text("value")]);
    let mut cache = Some(full(&tree));
    let original = cache.clone();
    assert!(apply(&mut None, vec![]).is_err());
    for path in [vec![0], vec![3], vec![4, 1], vec![0; MAX_DEPTH + 1]] {
        let mut bad = diff(None, &tree);
        bad[0].style.width = Some(10.);
        bad[2].path = path;
        assert!(apply(&mut cache, bad).is_err());
        assert_eq!(cache, original);
    }
    let mut bad = diff(None, &tree);
    bad[1].style.height = Some(f32::NAN);
    assert!(apply(&mut cache, bad).is_err());
    assert_eq!(cache, original);
    let mut large = diff(None, &tree);
    large[1].clipboard = Some("x".repeat(MAX_MESSAGE / 2));
    apply(&mut cache, large).unwrap();
    let mut more = diff(None, &tree).pop().unwrap();
    more.clipboard = Some("y".repeat(MAX_MESSAGE / 2));
    assert!(apply(&mut cache, vec![more]).is_err());
    assert!(cache.unwrap().children[1].clipboard.is_none());
}
