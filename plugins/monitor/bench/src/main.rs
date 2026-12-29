use anyhow::{Context, Result, ensure};
use std::{fs, path::Path, time::Instant};
use terust_plugin_protocol::{
    Message,
    host::{Op, Reply},
    patch::Token,
    ui::{Event, Kind, Node, Sample, Size},
};
use terust_plugin_runtime::{Guest, Output, registry::Manifest};

mod docker;

type Tree = Node<Token>;
fn us(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1e6
}
fn rss() -> f64 {
    let mut r = std::mem::MaybeUninit::uninit();
    // SAFETY: getrusage initializes r on success. macOS reports bytes, Linux reports KiB.
    unsafe {
        assert_eq!(libc::getrusage(libc::RUSAGE_SELF, r.as_mut_ptr()), 0);
        r.assume_init().ru_maxrss as f64
            / if cfg!(target_os = "macos") {
                1048576.
            } else {
                1024.
            }
    }
}
fn summary(mut v: Vec<f64>) -> [f64; 2] {
    v.sort_by(f64::total_cmp);
    [v[v.len() / 2], v[(v.len() * 95 / 100).min(v.len() - 1)]]
}
fn one(out: &Output) -> Result<(u64, &Op)> {
    ensure!(
        out.requests.len() == 1,
        "expected one request, got {:?}",
        out.requests
    );
    Ok((out.requests[0].id, &out.requests[0].op))
}
fn has(tree: &Tree, label: &str) -> bool {
    matches!(&tree.kind,Kind::Text(t) if t==label) || tree.children.iter().any(|n| has(n, label))
}
fn status(tree: &Tree) -> Option<&str> {
    match &tree.kind {
        Kind::Text(t) => Some(t),
        _ => tree.children.iter().rev().find_map(|n| status(n)),
    }
}
fn button(tree: &Tree, label: &str) -> Option<Token> {
    tree.children
        .iter()
        .find_map(|n| button(n, label))
        .or_else(|| tree.press.clone().filter(|_| has(tree, label)))
}
fn plot(tree: &Tree) -> Option<&[Sample]> {
    if let Kind::Plot(p) | Kind::Chart { data: p, .. } = &tree.kind {
        Some(&p.points)
    } else {
        tree.children.iter().find_map(|n| plot(n))
    }
}

fn warm_opens(info: &Manifest, code: &[u8], open: &Message<Token>) -> Result<[f64; 2]> {
    let mut warm = vec![];
    for _ in 0..25 {
        let start = Instant::now();
        let mut next = Guest::load_package(info, code)?;
        next.send(open)?;
        warm.push(us(start));
    }
    Ok(summary(warm))
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    let plugin = &args[1];
    let n = args[2].parse::<usize>()?;
    let procs = args[3].parse::<usize>()?;
    let step = args
        .get(4)
        .map(|v| v.parse::<usize>())
        .transpose()?
        .unwrap_or(2);
    ensure!((1..=2).contains(&step) && n > 0 && (2..=1200).contains(&procs));
    let dir = Path::new("target/plugins").join(plugin);
    let info = Manifest::parse(&fs::read_to_string(dir.join("plugin.toml"))?)?;
    ensure!(info.javascript);
    let code = fs::read(dir.join("plugin.js"))?;
    let open = Message::Open("fixture".into());
    let resize = Message::Resize(Size {
        width: 1250.,
        height: 750.,
    });
    let start = Instant::now();
    let mut g = Guest::load_package(&info, &code)?;
    let mut first = g.send(&open)?;
    let cold = us(start);
    if let Some(index) = first.requests.iter().position(|r| r.op == Op::Theme) {
        let theme = first.requests.remove(index);
        let reply = g.send(&Message::Reply(theme.id, Ok(Reply::Theme { dark: true })))?;
        ensure!(reply.requests.is_empty());
    }
    if plugin == "docker" {
        g.send(&resize)?;
        let mut stats = docker::run(&mut g, first, n, procs)?;
        stats["cold_us"] = cold.into();
        stats["warm_us"] = warm_opens(&info, &code, &open)?.into();
        stats["package_bytes"] = code.len().into();
        println!("{stats}");
        return Ok(());
    }
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../../tests/loopback.json"))?;
    let responses = &fixture["responses"];
    let command = responses[0][0].as_str().unwrap();
    let (id, op) = one(&first)?;
    ensure!(
        op == &Op::Exec {
            command: command.into(),
            stream: false
        }
    );
    let mut loading = g.send(&resize)?;
    if step == 1 {
        for label in ["2s", "5s", "10s"] {
            let token = button(loading.tree.as_ref().unwrap(), label).unwrap();
            loading = g.send(&Message::Input(token, Event::Press(0., 0.)))?;
        }
    }
    drop(loading);
    let initial_memory = g.linear_memory_bytes();
    let initial_rss = rss();
    let mounts = args
        .get(6)
        .map(|s| s.parse::<usize>())
        .transpose()?
        .unwrap_or(1);
    ensure!((1..=64).contains(&mounts));
    let churn = args.iter().any(|s| s == "churn");
    let bounded = args.iter().any(|s| s == "bounded");
    let sample = |id: u64, i: usize| {
        let mut data = responses[usize::from(i != 0)][1]
            .as_str()
            .unwrap()
            .to_string();
        if i >= 1 {
            data = data
                .replace("1700000002", &(1700000000 + i * step).to_string())
                .replace("uptime 122.00", &format!("uptime {}.00", 120 + i * step))
                .replace(
                    "250 0 130 810",
                    &format!("{} 0 130 {}", 250 + (i - 1) * 30, 810 + (i - 1) * 70),
                );
        }
        for mount in 1..mounts {
            data.push_str(&format!(
                "/dev/vdb{mount} 107374182400 {} 1000000 300000 /var/data/volume-{mount}\n",
                42949672960_u64 + 4096 * i as u64
            ));
        }
        for pid in 10000..10000 + procs - 2 {
            if churn {
                // ps pads its columns. Replace the workers at each refresh to
                // force the table to mount new rows while the plot grows.
                let pid = pid + i * procs;
                data.push_str(&format!(
                    "P 314 120 352 10901 4421 {pid:7} sample                    10 S 32768 worker-{pid}\n"
                ));
                continue;
            }
            data.push_str(&format!(
                "P 314 {} 352 10901 4421 {pid} sample 10 S 32768 worker-{pid}\n",
                pid + i
            ));
        }
        Message::Reply(
            id,
            Ok(Reply::Exit {
                code: 0,
                stdout: data.into_bytes(),
                stderr: vec![],
            }),
        )
    };
    let data = sample(id, 0);
    let start = Instant::now();
    let out = g.send(&data)?;
    let (check, op) = one(&out)?;
    ensure!(op == &Op::CanRepeat(command.into()));
    let mut out = g
        .send(&Message::Reply(check, Ok(Reply::Confirmed(true))))
        .context("render first sample")?;
    let last_mount = format!("/var/data/volume-{}", mounts - 1);
    if mounts > 1 {
        ensure!(has(out.tree.as_ref().unwrap(), &last_mount));
    }
    let first_us = us(start);
    let mut refresh = vec![];
    let mut bytes = vec![];
    // A complete frame should only schedule the next normal sample.
    let interval = |frame: &Output| -> Result<u64> {
        let (timer, op) = one(frame)?;
        ensure!(*op == Op::After(step as u32 * 1000));
        Ok(timer)
    };
    let mut timer = interval(&out)?;
    for i in 1..=n {
        let start = Instant::now();
        let fetch = g.send(&Message::Reply(timer, Ok(Reply::Done)))?;
        let timer_us = us(start);
        let (id, op) = one(&fetch)?;
        ensure!(
            op == &Op::Exec {
                command: command.into(),
                stream: false
            }
        );
        let data = sample(id, i);
        let start = Instant::now();
        out = g.send(&data).with_context(|| format!("sample {i}"))?;
        let elapsed = timer_us + us(start);
        timer = interval(&out).with_context(|| {
            let message = out.tree.as_ref().and_then(status);
            format!("sample {i}, {} bytes, {message:?}", g.linear_memory_bytes())
        })?;
        if i > n / 3 {
            refresh.push(elapsed);
            bytes.push((out.bytes + fetch.bytes) as f64);
        }
        let tree = out.tree.as_ref().context("missing sample tree")?;
        if mounts > 1 {
            ensure!(has(tree, &last_mount), "missing mount at {i}");
        }
        let points = plot(tree).context("missing plot")?;
        let expected = (i + 1).min(300 / step + 1);
        let minimum = if bounded { expected.min(32) } else { expected };
        ensure!(
            (minimum..=expected).contains(&points.len())
                && points.last().unwrap().id == (i + 1) as u64,
            "bad chart at {i}, got {} points",
            points.len()
        );
        if i == 1 {
            ensure!(
                has(tree, "40.0%") && has(tree, "75.0%"),
                "unexpected readings"
            );
        }
    }
    let memory = g.linear_memory_bytes();
    let peak = rss();
    let mut click = |label: &str| -> Result<usize> {
        let token = button(out.tree.as_ref().unwrap(), label)
            .with_context(|| format!("missing {label}"))?;
        out = g
            .send(&Message::Input(token, Event::Press(0., 0.)))
            .with_context(|| format!("click {label}"))?;
        if mounts > 1 && matches!(label, "Inodes" | "Space") {
            let tree = out.tree.as_ref().context("missing filesystems")?;
            ensure!(out.requests.is_empty() && has(tree, &last_mount));
            ensure!(has(tree, if label == "Inodes" { "30%" } else { "40%" }));
        }
        Ok(plot(out.tree.as_ref().unwrap()).unwrap_or_default().len())
    };
    let points = click("15m")?;
    if bounded {
        ensure!((32..n + 1).contains(&points), "expected history eviction");
    } else {
        ensure!(points == (n + 1).min(900 / step + 1));
    }
    if args.iter().any(|s| s == "verify") {
        if mounts > 1 {
            click("Inodes")?;
            click("Space")?;
        }
        for name in [
            "Load · 1/5/15m",
            "5m",
            "15m",
            "Memory",
            "Network",
            "Disk I/O",
            "R / W latency ms",
            "CPU",
            "Inspect peak",
            "api-worker",
            "Close",
        ] {
            click(name)?;
        }
        let light = g
            .send(&Message::ThemeChanged { dark: false })
            .context("switch to light theme")?;
        ensure!(light.changed > 0 && light.requests.is_empty());
        let dark = g
            .send(&Message::ThemeChanged { dark: true })
            .context("switch to dark theme")?;
        ensure!(dark.changed > 0 && dark.requests.is_empty());
        g.send(&Message::Escape)?;
        let offline = g.send(&Message::Disconnected)?;
        ensure!(offline.requests.is_empty());
        if mounts > 1 {
            let tree = offline.tree.as_ref().context("missing frozen sample")?;
            let token = button(tree, "Inodes").context("missing inode toggle")?;
            let inodes = g.send(&Message::Input(token, Event::Press(0., 0.)))?;
            ensure!(inodes.requests.is_empty() && has(inodes.tree.as_ref().unwrap(), &last_mount));
        }
    }
    let warm = warm_opens(&info, &code, &open)?;
    println!(
        "{}",
        serde_json::json!({
            "plugin":plugin, "processes":procs, "mounts":mounts, "churn":churn, "step":step, "refreshes":n,
            "package_bytes":code.len(), "cold_us":cold, "warm_us":warm,
            "first_sample_us":first_us,
            "refresh_us":summary(refresh), "frame_bytes":summary(bytes),
            "linear_open":initial_memory, "linear_end":memory,
            "rss_open_mib":initial_rss,"rss_peak_mib":peak,"points_15m":points
        })
    );
    Ok(())
}
