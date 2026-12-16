use super::*;
use terust_automation::{Engine, Session};

async fn tool(session: &std::sync::Arc<Session>, op: &str, args: Value) -> Result<Value> {
    session.call(op, args, Default::default()).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[cfg_attr(target_os = "linux", ignore = "requires a disposable Secret Service")]
async fn shared_engine_and_stdio_isolate_live_shells_across_restarts() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("vault.sqlite3");
    let vault = Vault::open(&path)?;
    let user = std::env::var("USER")?;
    let key = dir.path().join("identity");
    openssh::key(&key, "")?;
    let (_server, port) = openssh::start_openssh(dir.path(), &user, "").await?;
    let profile = ssh_profile(user, &key, port);
    let id = vault.save(None, &profile)?.0;
    let pin = russh::keys::load_public_key(dir.path().join("server.pub"))?
        .fingerprint(russh::keys::HashAlg::Sha256)
        .to_string();
    vault.trust(&profile.target.endpoint, &pin)?;
    vault.enable_mcp(true)?;
    #[cfg(target_os = "macos")]
    let _cleanup = Cleanup(rusqlite::Connection::open(&path)?.query_row(
        "SELECT account FROM vault_key",
        [],
        |r| r.get(0),
    )?);
    let client = vault.add_mcp_client("First")?;
    let other = vault.add_mcp_client("Second")?;
    let targets = vault.mcp_targets()?;
    for owner in [&client, &other] {
        vault.grant_mcp(
            owner.id,
            &targets,
            &Policy {
                access: Access::Full,
                ..Default::default()
            },
        )?;
    }
    let token = vault.mcp_token(&client)?;
    let engine = std::sync::Arc::new(Engine::new(vault.clone()));
    let service = engine.clone();
    let monitor = tokio::spawn(async move { service.maintain().await });
    let a = engine.open_session(&token)?;
    let b = engine.open_session(&token)?;
    let c = engine.open_session(&vault.mcp_token(&other)?)?;
    let host = json!({"host_id":id});
    let (sa, sb, sc) = tokio::try_join!(
        tool(&a, "open_session", host.clone()),
        tool(&b, "open_session", host.clone()),
        tool(&c, "open_session", host.clone())
    )?;
    let shells = [(&a, &sa), (&b, &sb), (&c, &sc)];
    for (owner, shell) in shells {
        let task = shell["task_id"].as_u64().unwrap();
        assert!((1..(1u64 << 53)).contains(&task));
        let list = tool(owner, "list_tasks", json!({})).await?;
        assert_eq!(list["tasks"].as_array().unwrap().len(), 1);
        assert_eq!(list["tasks"][0]["task_id"], task);
        for (peer, other_shell) in shells {
            if std::sync::Arc::ptr_eq(owner, peer) {
                continue;
            }
            assert_ne!(other_shell["task_id"], task);
            for op in [
                "get_task",
                "session_read",
                "session_write",
                "close_session",
                "cancel_task",
            ] {
                let error = tool(peer, op, json!({"task_id":task,"input":"exit\r"}))
                    .await
                    .unwrap_err();
                assert_eq!(error.to_string(), "task_unavailable");
            }
        }
    }
    tool(&a, "disconnect", host.clone()).await?;
    assert_eq!(
        tool(&a, "get_connection_status", host.clone()).await?["connected"],
        false
    );
    for peer in [&b, &c] {
        assert_eq!(
            tool(peer, "get_connection_status", host.clone()).await?["connected"],
            true
        );
    }
    engine.close_session(&a);
    timeout(Duration::from_secs(5), a.drained()).await?;
    let mut first = TestClient::start(dir.path(), &token).await?;
    let mut second = TestClient::start(dir.path(), &token).await?;
    let (left, right) = tokio::try_join!(
        first.tool("open_session", host.clone()),
        second.tool("open_session", host.clone())
    )?;
    first
        .wait_task(&left["task_id"], |s| s["status"] == "running")
        .await?;
    second
        .wait_task(&right["task_id"], |s| s["status"] == "running")
        .await?;
    let old_id = left["task_id"].as_u64().unwrap();
    assert_ne!(old_id, right["task_id"]);
    assert_ne!(old_id, sa["task_id"]);
    for op in [
        "get_task",
        "session_read",
        "session_write",
        "close_session",
        "cancel_task",
    ] {
        let mut request = json!({"task_id":old_id});
        if op == "session_write" {
            request["input"] = json!("exit\r");
        }
        let reply = second.tool(op, request).await?;
        assert_eq!(reply, json!({"error":"task_unavailable"}));
    }
    drop(first.input);
    timeout(Duration::from_secs(5), first.child.wait()).await??;
    let mut fresh = TestClient::start(dir.path(), &token).await?;
    let result = fresh
        .tool("exec", json!({"host_id":id,"command":"printf fresh"}))
        .await?;
    assert_eq!(result["stdout"], "fresh");
    assert_ne!(old_id, result["task_id"]);
    assert_eq!(
        fresh.tool("get_task", json!({"task_id":old_id})).await?["error"],
        "task_unavailable"
    );
    let own = json!({"task_id":right["task_id"]});
    assert_eq!(second.tool("get_task", own).await?["status"], "running");
    // Revocation must also reach a running command independently of the
    // interactive channel. Exercise an actual exec channel on the same SSH connection.
    let pending = second
        .tool(
            "exec",
            json!({
                "host_id":id, "command":"printf ready; sleep 12", "background":true
            }),
        )
        .await?;
    second
        .wait_task(&pending["task_id"], |s| s["stdout"] == "ready")
        .await?;
    vault.revoke_mcp_client(client.id)?;
    timeout(Duration::from_secs(6), async {
        tokio::try_join!(second.child.wait(), fresh.child.wait())?;
        b.drained().await;
        Ok::<_, anyhow::Error>(())
    })
    .await??;
    let audit = vault.recent_activity()?;
    assert!(audit.iter().any(|event| event.client == client.id
        && event.operation == "exec"
        && event.outcome == "unknown"
        && event.error.as_deref() == Some("cancelled")));
    assert!(
        tool(&b, "get_task", json!({"task_id":sb["task_id"]}))
            .await
            .is_err()
    );
    let write = tool(
        &c,
        "session_write",
        json!({
            "task_id":sc["task_id"], "input":"printf 'isolated-%s' live\r"
        }),
    )
    .await?;
    assert_eq!(write["queued"], true);
    timeout(Duration::from_secs(5), async {
        loop {
            let result = tool(&c, "session_read", json!({"task_id":sc["task_id"]})).await?;
            if result["stdout"].as_str().unwrap().contains("isolated-live") {
                break;
            }
            sleep(Duration::from_millis(25)).await;
        }
        Ok::<_, anyhow::Error>(())
    })
    .await??;
    engine.close_session(&c);
    timeout(Duration::from_secs(5), c.drained()).await?;
    monitor.abort();
    Ok(())
}
