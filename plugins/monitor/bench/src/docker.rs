//! Replay the Docker toolbar refresh, including streamed ps and stats.
use super::*;
use serde_json::{Value, json};

fn refresh(tree: &Tree) -> Option<Token> {
    if tree.style.tooltip.as_deref() == Some("Refresh") {
        return tree.press.clone();
    }
    tree.children.iter().find_map(|c| refresh(c))
}

fn stream(g: &mut Guest, out: Output, cmd: &str, data: &[u8]) -> Result<Output> {
    let (id, op) = one(&out)?;
    ensure!(matches!(op, Op::Exec { command, stream: true } if command == cmd));
    let mut bytes = out.bytes;
    for chunk in data.chunks(4096) {
        let part = g.send(&Message::Chunk {
            id,
            stderr: false,
            data: chunk.to_vec(),
        })?;
        ensure!(part.requests.is_empty());
        bytes += part.bytes;
    }
    let mut done = g.send(&Message::Reply(
        id,
        Ok(Reply::Exit {
            code: 0,
            stdout: vec![],
            stderr: vec![],
        }),
    ))?;
    done.bytes += bytes;
    Ok(done)
}

pub(super) fn run(g: &mut Guest, first: Output, n: usize, count: usize) -> Result<Value> {
    let fixture: Value = serde_json::from_str(include_str!("../../../docker/tests/loopback.json"))?;
    let replies = &fixture["responses"];
    let list_cmd = replies[0][0].as_str().unwrap();
    let stats_cmd = replies[1][0].as_str().unwrap();
    let mut row: Value = serde_json::from_str(replies[0][1].as_str().unwrap())?;
    let mut stat: Value = serde_json::from_str(replies[1][1].as_str().unwrap())?;
    let mut list = String::new();
    let mut stats = String::new();
    for i in 1..=count {
        row["ID"] = format!("{i:064x}").into();
        stat["ID"] = row["ID"].clone();
        row["Names"] = format!("sample-api-{i:04}").into();
        list.push_str(&format!("{row}\n"));
        stats.push_str(&format!("{stat}\n"));
    }
    let samples = [stats.clone(), stats.replace("8.2%", "9.3%")];
    let initial = g.linear_memory_bytes();
    let initial_rss = rss();
    let mut times = vec![];
    let mut sizes = vec![];
    let mut out = first;
    let mut first_us = 0.;
    for i in 0..=n {
        let action = if i == 0 {
            None
        } else {
            Some(refresh(out.tree.as_ref().unwrap()).context("missing Refresh")?)
        };
        let start = Instant::now();
        if let Some(token) = action {
            out = g.send(&Message::Input(token, Event::Press(0., 0.)))?;
        }
        out = stream(g, out, list_cmd, list.as_bytes()).context("docker ps")?;
        out = stream(g, out, stats_cmd, samples[i % 2].as_bytes()).context("docker stats")?;
        let elapsed = us(start);
        if i == 0 {
            first_us = elapsed;
        } else if i > n / 3 {
            times.push(elapsed);
            sizes.push(out.bytes as f64);
        }
        ensure!(out.requests.is_empty());
        let tree = out.tree.as_ref().context("missing Docker UI")?;
        ensure!(has(tree, "sample-api-0001") && has(tree, ["8.2%", "9.3%"][i % 2]));
    }
    Ok(json!({
        "plugin":"docker", "containers":count, "refreshes":n, "first_sample_us":first_us,
        "refresh_us":summary(times), "frame_bytes":summary(sizes),
        "linear_open":initial, "linear_end":g.linear_memory_bytes(),
        "rss_open_mib":initial_rss, "rss_peak_mib":rss(),
    }))
}
