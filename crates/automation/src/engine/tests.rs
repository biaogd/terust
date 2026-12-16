use super::*;

async fn pending(session: &Arc<Session>, host: i64) -> Result<u64> {
    session.online.store(true, Ordering::Release);
    let task = session
        .call(
            "exec",
            json!({"host_id":host, "command":"printf test", "background":true}),
            CancellationToken::new(),
        )
        .await?;
    let id = task["task_id"].as_u64().unwrap();
    tokio::task::yield_now().await;
    assert!(
        session
            .report()
            .jobs
            .iter()
            .any(|j| j.id == id && j.approval.is_some())
    );
    Ok(id)
}

#[tokio::test(start_paused = true)]
async fn admission_limits_and_cancellation_are_local_to_their_owner() -> Result<()> {
    let (seed, host) = jobs::tests::fixture()?;
    let token = seed.vault.mcp_token(&seed.client)?;
    let engine = Engine::new(seed.vault.clone());
    let a = engine.open_session(&token)?;
    let b = engine.open_session(&token)?;
    for _ in 0..4 {
        pending(&a, host).await?;
    }
    assert_eq!(
        pending(&a, host).await.unwrap_err().to_string(),
        "host_busy"
    );
    let keep = pending(&b, host).await?;
    for _ in 2..64 {
        engine.open_session(&token)?;
    }
    assert!(engine.open_session(&token).is_err());
    engine.close_session(&a);
    a.drained().await;
    assert_eq!(seed.vault.recent_activity()?.len(), 4);
    assert_eq!(b.report().jobs[0].id, keep);
    assert!(engine.open_session(&token).is_ok());
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn client_session_and_task_must_all_match() -> Result<()> {
    let (seed, host) = jobs::tests::fixture()?;
    let vault = &seed.vault;
    let token = vault.mcp_token(&seed.client)?;
    let second = vault.add_mcp_client("second")?;
    let other = vault.mcp_token(&second)?;
    let engine = Engine::new(vault.clone());
    let a = engine.open_session(&token)?;
    let b = engine.open_session(&token)?;
    let c = engine.open_session(&other)?;
    assert!(a.id() != b.id());
    assert!(Arc::ptr_eq(&a, &engine.session(&token, a.id())?));
    assert!(engine.session(&other, a.id()).is_err());
    assert!(engine.session("invalid", a.id()).is_err());
    assert!(engine.open_session("invalid").is_err());
    assert_eq!(
        c.call("list_hosts", json!({}), Default::default()).await?["hosts"],
        json!([])
    );
    vault.grant_mcp(second.id, &vault.mcp_targets()?, &seed.grants()?[0].policy)?;
    let id = pending(&a, host).await?;
    for peer in [&b, &c] {
        let other_id = pending(peer, host).await?;
        assert_ne!(id, other_id);
        for op in [
            "get_task",
            "cancel_task",
            "session_read",
            "session_write",
            "close_session",
        ] {
            let error = peer
                .call(op, json!({"task_id":id,"input":"test"}), Default::default())
                .await
                .unwrap_err();
            assert_eq!(error.to_string(), "task_unavailable");
        }
        let tasks = peer
            .call("list_tasks", json!({}), Default::default())
            .await?;
        assert_eq!(tasks["tasks"].as_array().unwrap().len(), 1);
        assert_eq!(tasks["tasks"][0]["task_id"], other_id);
        peer.control(Action::Allow(id));
        peer.control(Action::Cancel(id));
        assert!(peer.report().jobs[0].approval.is_some());
        peer.control(Action::Deny(other_id));
        tokio::task::yield_now().await;
        assert!(peer.report().jobs.is_empty());
        assert!(a.report().jobs[0].approval.is_some());
    }
    engine.close_session(&a);
    engine.close_session(&a);
    a.drained().await;
    assert!(engine.session(&token, a.id()).is_err());
    assert!(
        a.call("list_hosts", json!({}), Default::default())
            .await
            .is_err()
    );
    assert_eq!(
        vault.recent_activity()?[0].error.as_deref(),
        Some("cancelled")
    );
    let fresh = engine.open_session(&token)?;
    assert_ne!(pending(&fresh, host).await?, id);
    assert!(
        fresh
            .call("cancel_task", json!({"task_id":id}), Default::default())
            .await
            .is_err()
    );
    assert!(engine.session(&token, b.id()).is_ok());
    drop(engine);
    fresh.drained().await;
    assert!(fresh.closed.is_cancelled() && b.closed.is_cancelled() && c.closed.is_cancelled());
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn close_racing_with_admission_drains_every_accepted_job() -> Result<()> {
    let (seed, host) = jobs::tests::fixture()?;
    let engine = Engine::new(seed.vault.clone());
    let token = seed.vault.mcp_token(&seed.client)?;
    let session = engine.open_session(&token)?;
    session.online.store(true, Ordering::Release);
    let args = json!({"host_id":host,"command":"printf test","background":true});
    session
        .call("exec", args.clone(), Default::default())
        .await?;
    let barrier = Arc::new(tokio::sync::Barrier::new(17));
    let mut callers = tokio::task::JoinSet::new();
    for _ in 0..16 {
        let (barrier, session, args) = (barrier.clone(), session.clone(), args.clone());
        callers.spawn(async move {
            barrier.wait().await;
            session.call("exec", args, Default::default()).await
        });
    }
    barrier.wait().await;
    engine.close_session(&session);
    tokio::time::timeout(Duration::from_secs(3), session.drained()).await?;
    let records = seed.vault.recent_activity()?;
    assert!((1..=4).contains(&records.len()));
    assert!(
        records
            .iter()
            .all(|r| r.outcome == "not_executed" && r.error.as_deref() == Some("cancelled"))
    );
    while let Some(result) = callers.join_next().await {
        if let Err(e) = result? {
            assert!(matches!(
                e.to_string().as_str(),
                "session_unavailable" | "host_busy"
            ));
        }
    }
    assert_eq!(seed.vault.recent_activity()?.len(), records.len());
    assert!(session.report().jobs.is_empty());
    assert!(session.report().connections.is_empty());
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn revocation_stops_only_affected_sessions_and_quick_reenable_cannot_revive_them()
-> Result<()> {
    let (seed, host) = jobs::tests::fixture()?;
    let vault = &seed.vault;
    let token = vault.mcp_token(&seed.client)?;
    let client = vault.add_mcp_client("independent")?;
    let other = vault.mcp_token(&client)?;
    vault.grant_mcp(client.id, &vault.mcp_targets()?, &seed.grants()?[0].policy)?;
    let engine = Arc::new(Engine::new(vault.clone()));
    let maintainer = engine.clone();
    let maintenance = tokio::spawn(async move { maintainer.maintain().await });
    let a = engine.open_session(&token)?;
    let b = engine.open_session(&token)?;
    let c = engine.open_session(&other)?;
    pending(&a, host).await?;
    pending(&b, host).await?;
    let keep = pending(&c, host).await?;
    sleep(Duration::from_millis(600)).await;
    vault.revoke_mcp_client(seed.client.id)?;
    assert!(engine.session(&token, a.id()).is_err());
    tokio::time::timeout(Duration::from_secs(2), async {
        tokio::join!(a.drained(), b.drained());
    })
    .await?;
    assert_eq!(vault.recent_activity()?.len(), 2);
    assert_eq!(c.report().jobs[0].id, keep);
    let replacement = vault.add_mcp_client(&seed.client.label)?;
    assert!(
        engine
            .session(&vault.mcp_token(&replacement)?, a.id())
            .is_err()
    );
    vault.enable_mcp(false)?;
    vault.enable_mcp(true)?;
    assert!(engine.session(&other, c.id()).is_err());
    assert!(
        c.call("list_tasks", json!({}), Default::default())
            .await
            .is_err()
    );
    let fresh = engine.open_session(&other)?;
    tokio::time::timeout(Duration::from_secs(2), c.drained()).await?;
    assert!(
        fresh
            .call("list_hosts", json!({}), Default::default())
            .await
            .is_ok()
    );
    maintenance.abort();
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn policy_round_trip_never_restores_a_prior_approval() -> Result<()> {
    let (seed, host) = jobs::tests::fixture()?;
    let vault = &seed.vault;
    let engine = Engine::new(vault.clone());
    let session = engine.open_session(&vault.mcp_token(&seed.client)?)?;
    let id = pending(&session, host).await?;
    let original = session.grants()?.remove(0);
    let mut changed = original.policy.clone();
    changed.access = Access::SnippetsOnly;
    let targets = vault.mcp_targets()?;
    vault.grant_mcp(seed.client.id, &targets, &changed)?;
    vault.grant_mcp(seed.client.id, &targets, &original.policy)?;
    assert_ne!(original, session.grants()?[0]);
    session.control(Action::Allow(id));
    tokio::task::yield_now().await;
    assert!(
        session
            .call("get_task", json!({"task_id":id}), Default::default())
            .await
            .is_err()
    );
    assert_eq!(vault.recent_activity()?[0].outcome, "not_executed");
    assert_eq!(
        vault.recent_activity()?[0].error.as_deref(),
        Some("access_revoked")
    );
    Ok(())
}
