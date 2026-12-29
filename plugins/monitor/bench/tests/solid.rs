use anyhow::{Context, Result, ensure};
use std::{
    collections::{HashSet, VecDeque},
    fs,
    path::Path,
};
use terust_plugin_protocol::{
    Message,
    host::{Op, Reply},
    patch::Token,
    ui::{Event, Kind, Node, Size},
};
use terust_plugin_runtime::{Guest, Output, registry::Manifest};

type Tree = Node<Token>;

fn load(name: &str) -> Result<Guest> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../target/plugins")
        .join(name);
    Guest::load_package(
        &Manifest::parse(&fs::read_to_string(dir.join("plugin.toml"))?)?,
        &fs::read(dir.join("plugin.js"))?,
    )
}

fn unique_actions(tree: &Tree, tokens: &mut HashSet<Token>) -> Result<()> {
    for token in tree.press.iter().chain(&tree.context) {
        ensure!(tokens.insert(token.clone()), "aliased event");
    }
    if let Kind::Input { action, .. } = &tree.kind {
        ensure!(tokens.insert(action.clone()), "aliased input");
    }
    for child in &tree.children {
        unique_actions(child, tokens)?;
    }
    Ok(())
}

fn has(tree: &Tree, label: &str) -> bool {
    matches!(&tree.kind, Kind::Text(t) if t == label)
        || tree.children.iter().any(|child| has(child, label))
}

fn button(tree: &Tree, label: &str) -> Option<Token> {
    tree.children
        .iter()
        .find_map(|child| button(child, label))
        .or_else(|| tree.press.clone().filter(|_| has(tree, label)))
}

#[test]
#[ignore = "build plugins/monitor first"]
fn controls_and_event_bindings() -> Result<()> {
    replay(false)?;
    replay(true)
}

fn replay(many_cores: bool) -> Result<()> {
    let mut guest = load("monitor")?;
    let mut send = |message: Message<Token>| -> Result<Output> {
        let out = guest.send(&message)?;
        if let Some(tree) = &out.tree {
            unique_actions(tree, &mut HashSet::new())?;
        }
        Ok(out)
    };
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../../tests/loopback.json"))?;
    let open = send(Message::Open("fixture".into())).context("open")?;
    send(Message::Resize(Size {
        width: 1250.,
        height: 750.,
    }))?;
    let mut requests = VecDeque::from(open.requests);
    let mut sample = 0;
    let mut out = loop {
        let request = requests.pop_front().context("missing host request")?;
        let reply = match request.op {
            Op::Theme => Reply::Theme { dark: true },
            Op::CanRepeat(_) => Reply::Confirmed(true),
            Op::After(_) => Reply::Done,
            Op::Exec { .. } => {
                let mut stdout = fixture["responses"][sample][1].as_str().unwrap().to_owned();
                if many_cores {
                    let cpu = stdout
                        .lines()
                        .find(|s| s.starts_with("stat cpu0 "))
                        .unwrap()
                        .to_owned();
                    for id in 1..12 {
                        stdout.push_str(&cpu.replace("cpu0", &format!("cpu{id}")));
                        stdout.push('\n');
                    }
                    // Also exercise rows with and without data, and changing capacity.
                    stdout.push_str("/dev/sdb 0 0 0 0 /scratch\n");
                    stdout.push_str(&format!(
                        "/dev/sdc 1024000 {} 120 30 /cache\n",
                        950000 + sample
                    ));
                }
                sample += 1;
                Reply::Exit {
                    code: 0,
                    stdout: stdout.into_bytes(),
                    stderr: vec![],
                }
            }
            _ => anyhow::bail!("unexpected request"),
        };
        let out = send(Message::Reply(request.id, Ok(reply)))
            .with_context(|| format!("sample {sample}"))?;
        if sample == 2 {
            break out;
        }
        requests.extend(out.requests);
    };
    let pages: &[&str] = if many_cores {
        &["›", "C9", "C9", "‹"]
    } else {
        &[]
    };
    for label in pages.iter().copied().chain([
        "Pause",
        "C0",
        "C0",
        "Auto",
        "Dark",
        "Light",
        "Disk I/O",
        "R / W latency ms",
        "Read peak",
        "Inodes",
        "Memory",
        "Network",
        "CPU",
        "Latest",
        "PID",
        "api-worker",
        "Close",
    ]) {
        let token = button(out.tree.as_ref().context("missing tree")?, label)
            .with_context(|| format!("missing {label}"))?;
        out = send(Message::Input(token, Event::Press(0., 0.)))
            .with_context(|| format!("click {label}"))?;
    }
    send(Message::Resize(Size {
        width: 880.,
        height: 600.,
    }))?;
    send(Message::Disconnected)?;
    Ok(())
}
