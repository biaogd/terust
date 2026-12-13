use super::*;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;

// Stop between PUT and acknowledgement, after the journal is durable.
fn recovery_fixture() -> Result<(Engine, Vault, TcpListener, String)> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let v = Vault::open(Path::new(":memory:"))?;
    let source = Vault::open(Path::new(":memory:"))?;
    source.save_snippet(None, "remote", "echo remote")?;
    let mut e = Engine::default();
    let root = Identity::new();
    let secret = encode(root.0);
    let owner = Identity::new();
    let key = Zeroizing::new(rand::random());
    let mut header = Header::initial(&root, &owner, true, &key)?;
    let base = source.snapshot(true)?;
    let old = header.commit(&owner, "", &key, &base, None)?;
    e.pending = Some(Pending::Restore(
        State {
            server: format!("http://{}", listener.local_addr()?),
            device: Identity::new(),
            header,
            head: hash(&old.header),
            base,
            ancestor: None,
            recovery: None,
            paused: false,
            last: 0,
        },
        v.snapshot(true)?,
        Some(root),
    ));
    Ok((e, v, listener, secret))
}

fn receive(listener: &TcpListener) -> Result<(std::net::TcpStream, Vec<u8>)> {
    let (stream, _) = listener.accept()?;
    let mut reader = BufReader::new(stream);
    let mut size = None;
    for line in reader.by_ref().lines() {
        let line = line?;
        if line.is_empty() {
            break;
        }
        if let Some(n) = line.to_lowercase().strip_prefix("content-length: ") {
            size = Some(n.parse()?);
        }
    }
    let mut data = vec![0; size.context("missing length")?];
    reader.read_exact(&mut data)?;
    Ok((reader.into_inner(), data))
}

#[test]
fn recovery_survives_lost_ack_restart_and_concurrent_local_edits() -> Result<()> {
    let (mut engine, vault, listener, secret) = recovery_fixture()?;
    let local = vault.clone();
    let worker = std::thread::spawn(move || -> Result<()> {
        let (stream, first) = receive(&listener)?;
        let journal = local.sync_state()?.unwrap();
        assert!(!journal.contains(&secret));
        assert!(local.snippets()?.is_empty());
        let packet: Packet = serde_json::from_slice(&first)?;
        let state = load(&local)?.unwrap();
        let h = packet.verify(&state.header.root)?;
        assert_eq!(h.owner, state.device.id());
        assert_eq!(h.members()?.devices.len(), 1);
        local.save_snippet(None, "during", "echo during")?;
        drop(stream);
        let (mut stream, retry) = receive(&listener)?;
        assert_eq!(first, retry);
        let body = serde_json::json!({"head":hash(&packet.header)}).to_string();
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )?;
        Ok(())
    });
    assert!(engine.run(&vault, Action::Confirm).is_err());
    assert!(engine.status(&vault)?.recovering);
    drop(engine);
    let mut restarted = Engine::default();
    assert!(restarted.run(&vault, Action::Status)?.changed);
    worker.join().unwrap()?;
    let status = restarted.status(&vault)?;
    assert!(status.owner && status.connected && !status.recovering);
    assert_eq!(status.pending, 1);
    assert_eq!(vault.snippets()?.len(), 2);
    assert!(load(&vault)?.unwrap().ancestor.is_none());
    Ok(())
}

#[test]
fn failed_recovery_import_never_issues_the_owner_change() -> Result<()> {
    let (mut engine, vault, listener, _) = recovery_fixture()?;
    listener.set_nonblocking(true)?;
    let Some(Pending::Restore(state, _, _)) = engine.pending.as_mut() else {
        unreachable!()
    };
    // A remote snippet references a host that is missing from its snapshot.
    let Some(terust_vault::sync::Record::Snippet { targets, .. }) = state.base.values_mut().next()
    else {
        unreachable!()
    };
    targets.push("host:missing".into());
    let err = engine.run(&vault, Action::Confirm).err().unwrap();
    assert!(err.is::<Conflict>(), "{err}");
    assert!(vault.sync_state()?.is_none());
    assert!(vault.snippets()?.is_empty());
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    Ok(())
}

#[test]
fn recovery_rejected_before_commit_leaves_local_data_untouched() -> Result<()> {
    let (mut engine, vault, listener, _) = recovery_fixture()?;
    let worker = std::thread::spawn(move || -> Result<()> {
        let (mut stream, _) = receive(&listener)?;
        write!(stream, "HTTP/1.1 409 Conflict\r\nContent-Length: 0\r\n\r\n")?;
        Ok(())
    });
    assert!(engine.run(&vault, Action::Confirm).is_err());
    worker.join().unwrap()?;
    assert!(vault.sync_state()?.is_none());
    assert!(vault.snippets()?.is_empty());
    Ok(())
}
