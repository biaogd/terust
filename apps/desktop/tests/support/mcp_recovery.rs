use super::*;
use tokio::{
    io::copy_bidirectional,
    net::{TcpListener, TcpStream},
    sync::oneshot,
};

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[cfg_attr(target_os = "linux", ignore = "requires a disposable Secret Service")]
async fn lost_connections_never_replay_commands() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("vault.sqlite3");
    let vault = Vault::open(&path)?;
    let user = std::env::var("USER")?;
    let key = dir.path().join("identity");
    openssh::key(&key, "")?;
    let (_server, port) = openssh::start_openssh(dir.path(), &user, "").await?;
    let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
    let profile = ssh_profile(user, &key, listener.local_addr()?.port());
    let id = vault.save(None, &profile)?.0;
    let pin = russh::keys::load_public_key(dir.path().join("server.pub"))?
        .fingerprint(russh::keys::HashAlg::Sha256)
        .to_string();
    vault.trust(&profile.target.endpoint, &pin)?;
    vault.enable_mcp(true)?;
    let client = vault.add_mcp_client("Recovery")?;
    #[cfg(target_os = "macos")]
    let _cleanup = Cleanup(rusqlite::Connection::open(&path)?.query_row(
        "SELECT account FROM vault_key",
        [],
        |r| r.get(0),
    )?);
    let policy = Policy {
        access: Access::Full,
        ..Default::default()
    };
    vault.grant_mcp(client.id, &vault.mcp_targets()?, &policy)?;
    let mut agent = TestClient::start(dir.path(), &vault.mcp_token(&client)?).await?;
    let (cut, dropped) = oneshot::channel();
    let relay = tokio::spawn(async move {
        // Lose the first connection before login and the second after stdout.
        drop(listener.accept().await?.0);
        {
            let (mut proxy, _) = listener.accept().await?;
            let mut upstream = TcpStream::connect(("127.0.0.1", port)).await?;
            tokio::select! {
                _ = dropped => (),
                _ = copy_bidirectional(&mut proxy, &mut upstream) => anyhow::bail!("early disconnect"),
            }
        }
        let (mut proxy, _) = listener.accept().await?;
        let mut upstream = TcpStream::connect(("127.0.0.1", port)).await?;
        copy_bidirectional(&mut proxy, &mut upstream).await?;
        Ok::<_, anyhow::Error>(())
    });

    let counter = dir.path().join("executions");
    let path = counter.to_string_lossy().replace('\'', "'\\''");
    let command = format!("printf x >> '{path}'; printf started; sleep 5");
    let before = agent
        .tool("exec", json!({"host_id":id,"command":command,"timeout":4}))
        .await?;
    assert_eq!(before["outcome"], "not_executed", "{before}");
    assert!(!counter.exists());
    agent.check_result(&vault, &before).await?;

    let pending = agent
        .tool(
            "exec",
            json!({"host_id":id,"command":command,"background":true}),
        )
        .await?;
    let task = &pending["task_id"];
    agent.wait_task(task, |r| r["stdout"] == "started").await?;
    cut.send(()).unwrap();
    let lost = agent.wait_task(task, |r| r["finished"] == true).await?;
    assert_eq!(lost["error"], "disconnected", "{lost}");
    assert_eq!(lost["outcome"], "unknown");
    assert_eq!(lost["retry_safe"], false);
    assert_eq!(lost["stdout"], "started");
    agent.check_result(&vault, &lost).await?;
    assert_eq!(std::fs::read(&counter)?, b"x");

    let timed = agent
        .tool("exec", json!({"host_id":id,"command":command,"timeout":2}))
        .await?;
    assert_eq!(timed["error"], "timed_out", "{timed}");
    assert_eq!(timed["outcome"], "unknown");
    assert_eq!(timed["retry_safe"], false);
    assert_eq!(timed["stdout"], "started");
    agent.check_result(&vault, &timed).await?;

    let pending = agent
        .tool(
            "exec",
            json!({"host_id":id,"command":command,"background":true}),
        )
        .await?;
    let task = &pending["task_id"];
    agent.wait_task(task, |r| r["stdout"] == "started").await?;
    let neighbour = agent
        .tool(
            "exec",
            json!({"host_id":id,"command":"printf ready; sleep 1; printf done","background":true}),
        )
        .await?;
    let other = &neighbour["task_id"];
    agent.wait_task(other, |r| r["stdout"] == "ready").await?;
    agent.tool("cancel_task", json!({"task_id":task})).await?;
    let cancelled = agent.wait_task(task, |r| r["finished"] == true).await?;
    assert_eq!(cancelled["outcome"], "unknown");
    assert_eq!(cancelled["error"], "cancelled");
    let sibling = agent.wait_task(other, |r| r["finished"] == true).await?;
    assert_eq!(sibling["stdout"], "readydone");
    assert_eq!(sibling["exit_code"], 0);
    assert_eq!(std::fs::read(&counter)?, b"xxx");
    relay.abort();
    Ok(())
}
