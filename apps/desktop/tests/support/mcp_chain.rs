use super::*;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[cfg_attr(target_os = "linux", ignore = "requires a disposable Secret Service")]
async fn only_the_destination_is_authorized_through_two_gateways() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("vault.sqlite3");
    let vault = Vault::open(&path)?;
    let user = std::env::var("USER")?;
    let mut servers = Vec::new();
    let mut ids = Vec::new();
    for (name, config) in [
        ("first", "AllowTcpForwarding local\nMaxSessions 0"),
        ("second", "AllowTcpForwarding local\nMaxSessions 0"),
        ("destination", "Subsystem sftp internal-sftp"),
    ] {
        let root = dir.path().join(name);
        std::fs::create_dir(&root)?;
        let key = root.join("identity");
        openssh::key(&key, "")?;
        let (server, port) = openssh::start_openssh(&root, &user, config).await?;
        servers.push(server);
        let mut profile = ssh_profile(user.clone(), &key, port);
        profile.label = name.into();
        if name == "destination" {
            profile.host_chain = ids.clone();
        }
        ids.push(vault.save(None, &profile)?);
        let fp = terust_ssh::server_host_key(&profile.target.endpoint).await?;
        vault.trust(&profile.target.endpoint, &fp.fingerprint)?;
    }
    vault.enable_mcp(true)?;
    let client = vault.add_mcp_client("Chain")?;
    #[cfg(target_os = "macos")]
    let _cleanup = Cleanup(rusqlite::Connection::open(&path)?.query_row(
        "SELECT account FROM vault_key",
        [],
        |r| r.get(0),
    )?);
    let root = dir.path().join("share");
    std::fs::create_dir(&root)?;
    let root = root.canonicalize()?;
    let policy = Policy {
        access: Access::Full,
        files: Files::Read,
        root: root.to_string_lossy().into(),
        ..Default::default()
    };
    let grant = || {
        let mut targets = vault.mcp_targets()?;
        targets.retain(|(h, _)| h.id == ids[2]);
        vault.grant_mcp(client.id, &targets, &policy)
    };
    grant()?;
    let mut agent = TestClient::start(dir.path(), &vault.mcp_token(&client)?).await?;
    let id = ids[2].0;
    let catalog = agent.tool("list_hosts", json!({})).await?;
    assert_eq!(catalog["hosts"].as_array().unwrap().len(), 1);
    assert_eq!(catalog["hosts"][0]["id"], id);
    assert!(!catalog.to_string().contains("127.0.0.1"));
    for gateway in &ids[..2] {
        let run = json!({"host_id":gateway.0,"command":"true"});
        assert_eq!(
            agent.tool("exec", run).await?["error"],
            "host_not_authorized"
        );
    }
    let run = json!({"host_id":id,"command":"printf chained"});
    let result = agent.tool("exec", run.clone()).await?;
    assert_eq!(result["stdout"], "chained", "{result}");
    let files = agent
        .tool("list_directory", json!({"host_id":id,"path":root}))
        .await?;
    assert_eq!(files["entries"], json!([]), "{files}");
    let shell = agent.tool("open_session", json!({"host_id":id})).await?;
    assert_eq!(shell["status"], "running", "{shell}");
    vault.enable_mcp_http(true)?;
    let runtime = tokio::runtime::Handle::current();
    let monitor = Monitor::start(ipc::socket_path(&path), vault.mcp_control_key()?, &runtime)?;
    let listener =
        terust_mcp::http::Listener::start(vault.clone(), monitor.local_control(), 0, &runtime)?;
    let mut http = http::Http::new(listener.port(), &vault.mcp_token(&client)?)?;
    http.init().await?;
    let result = http.tool("exec", run.clone()).await?;
    assert_eq!(result["stdout"], "chained", "{result}");

    // The destination is locally reachable. A direct fallback would succeed.
    let second = vault.login(ids[1])?.host.profile.target.endpoint;
    let pin = vault
        .known_hosts()?
        .into_iter()
        .find(|p| p.endpoint == second)
        .unwrap();
    vault.replace_trusted_key(&pin, "wrong")?;
    assert_eq!(
        http.tool("exec", run.clone()).await?["error"],
        "host_not_authorized"
    );
    listener.shutdown().await;
    assert_eq!(
        agent.tool("list_hosts", json!({})).await?["hosts"],
        json!([])
    );
    assert_eq!(
        agent.tool("exec", run.clone()).await?["error"],
        "host_not_authorized"
    );
    grant()?;
    let failed = agent.tool("exec", run.clone()).await?;
    assert_eq!(failed["error"], "host_key_changed", "{failed}");
    assert_eq!(failed["outcome"], "not_executed");
    let wrong = vault
        .known_hosts()?
        .into_iter()
        .find(|p| p.endpoint == second)
        .unwrap();
    vault.replace_trusted_key(&wrong, &pin.fingerprint)?;
    assert!(vault.mcp_grants(client.id)?.is_empty());
    grant()?;
    drop(servers.remove(0));
    let failed = agent.tool("exec", run).await?;
    assert_eq!(failed["error"], "connection_failed", "{failed}");
    assert_eq!(failed["outcome"], "not_executed");
    Ok(())
}
