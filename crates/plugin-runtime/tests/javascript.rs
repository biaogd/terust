use std::fs;
use terust_plugin_runtime::{
    Guest,
    registry::{Manifest, Package},
};

const MANIFEST: &str = include_str!("../../../packages/tests/plugin.toml");

#[test]
fn runtime_is_explicit_and_abi_bound() {
    assert!(Manifest::parse(MANIFEST).unwrap().javascript);
    for invalid in [
        MANIFEST.replace("javascript", "node"),
        MANIFEST.replace("abi = 8", "abi = 7"),
        MANIFEST.replace("abi = 8", "abi = 10"),
    ] {
        assert!(Manifest::parse(&invalid).is_err());
    }
    assert!(
        !Manifest::parse(&MANIFEST.replace("runtime = \"javascript\"", ""))
            .unwrap()
            .javascript
    );
    assert!(Guest::load(b"let x = 1;").is_err());
}

#[test]
fn validate_without_running_bundle() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    fs::write(path.join("plugin.toml"), MANIFEST).unwrap();
    for invalid in [b"const =".as_slice(), b"\0", b"\xff", b""] {
        fs::write(path.join("plugin.js"), invalid).unwrap();
        assert!(Package::read(path).is_err());
    }
    let module = b"throw Error('only at launch')";
    fs::write(path.join("plugin.js"), module).unwrap();
    #[cfg(feature = "quickjs")]
    {
        let pkg = Package::read(path).unwrap();
        let e = Guest::load_package(pkg.manifest(), module).err().unwrap();
        assert!(e.to_string().contains("only at launch"), "{e}");
    }
    #[cfg(not(feature = "quickjs"))]
    assert!(
        Package::read(path)
            .err()
            .unwrap()
            .to_string()
            .contains("disabled")
    );
}

#[cfg(feature = "quickjs")]
#[test]
fn shared_bridge_enforces_the_declared_chart_abi() {
    use terust_plugin_sdk::{Frame, Message, patch::diff, ui::*};
    let tree = sparkline::<u8>(vec![0.2, 0.4], ChartVariant::Bar, 0x123456);
    let bytes = postcard::to_allocvec(&Frame {
        patches: diff(None, &tree),
        requests: vec![],
        light: None,
    })
    .unwrap();
    let js = format!(
        "function terustDispatch(){{}} function terustFlush(){{return new Uint8Array({bytes:?}).buffer}}"
    );
    let open = Message::Open(String::new());
    for abi in [8, 9] {
        let info = Manifest::parse(&MANIFEST.replace("abi = 8", &format!("abi = {abi}"))).unwrap();
        let mut guest = Guest::load_package(&info, js.as_bytes()).unwrap();
        let result = guest.send(&open);
        if abi == 8 {
            assert!(result.err().unwrap().to_string().contains("ABI 9"));
        } else {
            assert!(matches!(
                result.unwrap().tree.unwrap().kind,
                Kind::Sparkline { .. }
            ));
        }
    }
}

#[cfg(feature = "quickjs")]
#[test]
fn promise_jobs_share_one_deadline_after_idle() {
    use std::time::{Duration, Instant};
    let manifest = Manifest::parse(MANIFEST).unwrap();
    let mut guest = Guest::load_package(
        &manifest,
        br#"
        function loop(){Promise.resolve().then(loop)}
        function terustDispatch(){loop()}
        function terustFlush(){return new ArrayBuffer(1)}
    "#,
    )
    .unwrap();
    // Waiting for an SSH reply between events must not consume the next
    // event's execution time. The promise chain must not reset it either.
    std::thread::sleep(Duration::from_millis(1100));
    let start = Instant::now();
    let e = guest
        .send(&terust_plugin_protocol::Message::Open(String::new()))
        .err()
        .unwrap();
    let elapsed = start.elapsed();
    assert!(
        format!("{e:#}").contains("timed out after 1 second"),
        "{e:#}"
    );
    assert!(
        (Duration::from_secs(1)..Duration::from_secs(4)).contains(&elapsed),
        "{elapsed:?}"
    );
}

#[cfg(feature = "quickjs")]
#[test]
fn interrupt_top_level_javascript() {
    let manifest = Manifest::parse(MANIFEST).unwrap();
    let e = Guest::load_package(&manifest, b"while (true) {}")
        .err()
        .unwrap();
    assert!(
        format!("{e:#}").contains("timed out after 1 second"),
        "{e:#}"
    );
}

#[cfg(feature = "quickjs")]
#[test]
#[ignore = "build packages/tests with the TSX CLI first"]
fn tsx_roundtrip() -> anyhow::Result<()> {
    use terust_plugin_protocol::{
        Message::*,
        host::{Op, Reply as Response},
        ui::{Event, Kind, Size},
    };
    use terust_plugin_runtime::registry::Registry;
    let dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/plugins/tsx-test");
    let mut registry = Registry::open(std::path::Path::new(":memory:"))?;
    registry.install(Package::read(&dir)?)?;
    let installed = registry.list()?.pop().unwrap();
    let bytes = registry.module(&installed)?;
    let mut guest = Guest::load_package(&installed.info, &bytes)?;
    let title = "生产 🦀".repeat(24);
    let first = guest.send(&Open(title.clone()))?;
    let initial = first.tree.unwrap();
    assert_eq!(initial.children[0].kind, Kind::Text(title));
    let req = &first.requests[0];
    assert_eq!(
        req.op,
        Op::Exec {
            command: "uptime".into(),
            stream: true
        }
    );
    let idle = guest.send(&Resize(Size {
        width: 300.,
        height: 480.,
    }))?;
    assert_eq!(idle.changed, 0);
    let change = guest.send(&Chunk {
        id: req.id,
        stderr: true,
        data: "远程输出 🚀".as_bytes().to_vec(),
    })?;
    assert_eq!(change.changed, 1);
    assert_eq!(
        change.tree.unwrap().children[1].kind,
        Kind::Text("远程输出 🚀".into())
    );
    let timer = guest.send(&Reply(
        req.id,
        Ok(Response::Exit {
            stdout: vec![],
            stderr: vec![],
            code: 257,
        }),
    ))?;
    assert_eq!(
        timer.tree.unwrap().children[0].kind,
        Kind::Text("257".into())
    );
    assert_eq!(timer.requests[0].op, Op::After(500));
    let cancel = guest.send(&Escape)?;
    assert_eq!(cancel.requests[0].op, Op::Cancel);
    assert_eq!(cancel.requests[0].id, timer.requests[0].id);
    assert_eq!(
        cancel.tree.unwrap().children[0].kind,
        Kind::Text("Error: Cancelled".into())
    );
    let click = |node: &terust_plugin_protocol::ui::Node<Vec<u8>>| {
        Input(node.press.clone().unwrap(), Event::Press(1., 2.))
    };
    let reverse = click(&initial.children[2]);
    let last = &initial.children[3].children[2];
    let reversed = guest.send(&reverse)?;
    assert_eq!(reversed.changed, 1);
    assert_eq!(&reversed.tree.unwrap().children[3].children[0], last);
    let remove = click(last);
    assert_eq!(
        guest.send(&remove)?.tree.unwrap().children[3]
            .children
            .len(),
        2
    );
    assert_eq!(guest.send(&remove)?.changed, 0);
    let deny = guest.send(&click(&initial.children[4]))?;
    let request = &deny.requests[0];
    assert!(!installed.info.allows(&request.op));
    let err = guest.send(&Reply(request.id, Err("Denied".into())))?;
    assert_eq!(
        err.tree.unwrap().children[0].kind,
        Kind::Text("Error: Denied".into())
    );
    let mut second = Guest::load_package(&installed.info, &bytes)?;
    assert_eq!(
        second
            .send(&Open("independent".into()))?
            .tree
            .unwrap()
            .children[3]
            .children
            .len(),
        3
    );
    let closing = guest.send(&Disconnected)?;
    assert!(closing.requests.is_empty());
    assert_eq!(
        closing.tree.unwrap().children[0].kind,
        Kind::Text("closed".into())
    );
    Ok(())
}
