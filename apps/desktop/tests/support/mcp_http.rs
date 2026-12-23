use super::*;
use reqwest::{Client, RequestBuilder};
use terust_mcp::http::Listener;

pub(super) struct Http {
    client: Client,
    url: String,
    token: String,
    session: String,
    seq: u32,
}
impl Http {
    pub(super) fn new(port: u16, token: &str) -> Result<Self> {
        Ok(Self {
            client: Client::builder()
                .no_proxy()
                .timeout(Duration::from_secs(15))
                .build()?,
            url: format!("http://127.0.0.1:{port}/mcp"),
            token: token.to_string(),
            session: String::new(),
            seq: 0,
        })
    }
    fn request(&self, method: reqwest::Method) -> RequestBuilder {
        let mut r = self
            .client
            .request(method, &self.url)
            .bearer_auth(&self.token)
            .header("Accept", "application/json, text/event-stream")
            .header("Content-Type", "application/json");
        if !self.session.is_empty() {
            r = r
                .header("Mcp-Session-Id", &self.session)
                .header("MCP-Protocol-Version", "2025-11-25");
        }
        r
    }
    fn post(&self) -> RequestBuilder {
        self.request(reqwest::Method::POST)
    }
    async fn rpc(&mut self, op: &str, params: Value) -> Result<Value> {
        self.seq += 1;
        let msg = json!({"jsonrpc":"2.0","id":self.seq,"method":op,"params":params});
        let r = self
            .post()
            .body(msg.to_string())
            .send()
            .await?
            .error_for_status()?;
        if op == "initialize" {
            self.session = r.headers()["mcp-session-id"].to_str()?.to_string();
        }
        let body = r.text().await?;
        let result: Value = serde_json::from_str(
            body.lines()
                .filter_map(|l| l.strip_prefix("data:"))
                .find(|l| l.trim().starts_with('{'))
                .unwrap_or(&body),
        )?;
        assert_eq!(result["id"], self.seq);
        anyhow::ensure!(
            result.get("error").is_none(),
            "RPC error: {}",
            result["error"]
        );
        Ok(result["result"].clone())
    }
    pub(super) async fn init(&mut self) -> Result<()> {
        self.session.clear();
        let result=self.rpc("initialize",json!({"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"1"}})).await?;
        assert_eq!(result["serverInfo"]["name"], "terust");
        let msg = json!({"jsonrpc":"2.0","method":"notifications/initialized"});
        assert_eq!(
            self.post().body(msg.to_string()).send().await?.status(),
            202
        );
        Ok(())
    }
    pub(super) async fn tool(&mut self, name: &str, args: Value) -> Result<Value> {
        let r = self
            .rpc("tools/call", json!({"name":name,"arguments":args}))
            .await?;
        Ok(r["structuredContent"].clone())
    }
}

#[tokio::test]
async fn http_requires_explicit_enablement_and_binds_all_methods_to_one_session() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let vault = Vault::open(Path::new(":memory:"))?;
    vault.enable_mcp(true)?;
    let a = vault.add_mcp_client("first")?;
    let b = vault.add_mcp_client("second")?;
    let runtime = tokio::runtime::Handle::current();
    let monitor = Monitor::start(
        ipc::socket_path(&dir.path().join("test")),
        vault.mcp_control_key()?,
        &runtime,
    )?;
    let start = |port| Listener::start(vault.clone(), monitor.local_control(), port, &runtime);
    assert!(start(0).is_err());
    vault.enable_mcp_http(true)?;
    let listener = start(0)?;
    let port = listener.port();
    assert!(start(port).is_err());
    let mut one = Http::new(port, &vault.mcp_token(&a)?)?;
    let mut two = Http::new(port, &vault.mcp_token(&b)?)?;
    assert_eq!(one.client.post(&one.url).send().await?.status(), 401);
    let unknown = Http::new(port, "unregistered-client")?;
    assert_eq!(unknown.post().send().await?.status(), 401);
    assert!(monitor.reports().is_empty());
    assert_eq!(
        one.post()
            .header("Origin", "https://example.invalid")
            .send()
            .await?
            .status(),
        403
    );
    assert_eq!(
        one.post()
            .header("Host", "example.invalid")
            .send()
            .await?
            .status(),
        403
    );
    assert_eq!(
        one.post()
            .header("Authorization", "Bearer duplicate")
            .send()
            .await?
            .status(),
        400
    );
    assert_eq!(
        one.post()
            .body(vec![0; 1024 * 1024 + 1])
            .send()
            .await?
            .status(),
        413
    );
    assert_eq!(one.post().body("{}").send().await?.status(), 400);
    tokio::try_join!(one.init(), two.init())?;
    assert_ne!(one.session, two.session);
    let tools = one.rpc("tools/list", json!({})).await?;
    assert!(
        tools["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["name"] == "exec")
    );
    assert_eq!(two.tool("list_hosts", json!({})).await?["hosts"], json!([]));
    for method in [
        reqwest::Method::POST,
        reqwest::Method::GET,
        reqwest::Method::DELETE,
    ] {
        let mut imposter = Http::new(port, &two.token)?;
        imposter.session = one.session.clone();
        assert_eq!(imposter.request(method).send().await?.status(), 404);
    }
    assert!(
        one.request(reqwest::Method::DELETE)
            .send()
            .await?
            .status()
            .is_success()
    );
    assert_eq!(one.post().send().await?.status(), 404);
    one.init().await?;
    vault.revoke_mcp_client(a.id)?;
    assert_eq!(one.post().send().await?.status(), 401);
    two.rpc("ping", json!({})).await?;
    listener.shutdown().await;
    assert!(
        tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .is_err()
    );
    let listener = start(port)?;
    assert_eq!(two.post().send().await?.status(), 404);
    two.init().await?;
    vault.enable_mcp_http(false)?;
    timeout(Duration::from_secs(3), async {
        while listener.running() || !monitor.reports().is_empty() {
            sleep(Duration::from_millis(25)).await;
        }
    })
    .await?;
    listener.shutdown().await;
    assert_eq!(vault.authenticate_mcp(&two.token)?, b);
    Ok(())
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn http_three_sessions_share_approvals_but_never_tasks_or_outputs() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let vault = Vault::open(Path::new(":memory:"))?;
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
    vault.enable_mcp_http(true)?;
    let a = vault.add_mcp_client("巡检助手·华东")?;
    let b = vault.add_mcp_client("Claude Code")?;
    for (client, access) in [(&a, Access::AskBeforeChanges), (&b, Access::Full)] {
        vault.grant_mcp(
            client.id,
            &vault.mcp_targets()?,
            &Policy {
                access,
                ..Default::default()
            },
        )?;
    }
    let runtime = tokio::runtime::Handle::current();
    let monitor = Monitor::start(
        ipc::socket_path(&dir.path().join("vault")),
        vault.mcp_control_key()?,
        &runtime,
    )?;
    let listener = Listener::start(vault.clone(), monitor.local_control(), 0, &runtime)?;
    let mut first = Http::new(listener.port(), &vault.mcp_token(&a)?)?;
    let mut second = Http::new(listener.port(), &vault.mcp_token(&a)?)?;
    let mut third = Http::new(listener.port(), &vault.mcp_token(&b)?)?;
    tokio::try_join!(first.init(), second.init(), third.init())?;
    let query = json!({"host_id":id,"command":"id -u; printf ready | grep -E 'ready|ok'"});
    let result = timeout(Duration::from_secs(6), first.tool("exec", query.clone())).await??;
    assert_eq!(result["outcome"], "success", "{result}");
    let approve = async {
        loop {
            let reports = monitor.reports();
            let pending: Vec<_> = reports
                .iter()
                .filter_map(|(peer, r)| {
                    let j = r.jobs.iter().find(|j| j.approval.is_some())?;
                    assert!(r.http);
                    assert_eq!(
                        j.task.as_ref().and_then(|t| t.name.as_deref()),
                        Some("Shared name")
                    );
                    assert!(j.command.is_none());
                    assert_eq!(r.client, a.id);
                    // HTTP initialization identifies both sessions as "test".
                    // The approval must identify the locally registered client.
                    assert_eq!(r.label, a.label);
                    let request = j.approval.as_ref().unwrap();
                    assert!(request.ends_with("; sleep 0; true"), "{request}");
                    let detail = j.approval_detail.as_ref().unwrap();
                    assert_eq!(detail.reason, ipc::ApprovalReason::Command);
                    assert_eq!(detail.risks.len(), 1);
                    assert_eq!(detail.risks[0].kind, ipc::RiskKind::Unverified);
                    assert_eq!(&request[detail.risks[0].range.clone()], "sleep 0");
                    Some((*peer, j.id, request.contains("first")))
                })
                .collect();
            if pending.len() == 2 {
                for (peer, id, allow) in pending {
                    monitor.send(
                        peer,
                        if allow {
                            Action::Allow(id)
                        } else {
                            Action::Deny(id)
                        },
                    );
                }
                return;
            }
            sleep(Duration::from_millis(25)).await;
        }
    };
    let (x, y, z, done) = tokio::join!(
        first.tool("exec", json!({"host_id":id,"command":"printf first; sleep 0; true","task_name":"Shared name","task_group_id":"release"})),
        second.tool("exec", json!({"host_id":id,"command":"printf second; sleep 0; true","task_name":"Shared name","task_group_id":"release"})),
        third.tool("exec", json!({"host_id":id,"command":"printf third","task_name":"Shared name","task_group_id":"release"})),
        timeout(Duration::from_secs(6), approve)
    );
    done?;
    let (x, y, z) = (x?, y?, z?);
    assert_eq!(x["stdout"], "first");
    assert_eq!(y["error"], "approval_denied");
    assert_eq!(z["stdout"], "third");
    let rows = vault.recent_activity()?;
    let groups: std::collections::BTreeSet<_> =
        rows.iter().filter_map(|a| a.task.as_ref()?.group).collect();
    assert_eq!(
        groups.len(),
        3,
        "IDs must be scoped to each authenticated session"
    );
    assert!(rows.iter().all(|a| a.command.is_none()));
    let previous = rows
        .iter()
        .find(|r| r.client == b.id)
        .unwrap()
        .task
        .as_ref()
        .unwrap();
    let again = third
        .tool(
            "exec",
            json!({"host_id":id,"command":"printf next","task_group_id":"release"}),
        )
        .await?;
    let latest = vault.recent_activity()?.remove(0).task.unwrap();
    assert_eq!(again["stdout"], "next");
    assert_eq!(previous.group, latest.group);
    assert_eq!(latest.name.as_deref(), Some("Shared name"));
    assert_ne!(previous.job, latest.job);
    for peer in [&mut second, &mut third] {
        let result = peer
            .tool("get_task", json!({"task_id":x["task_id"]}))
            .await?;
        assert_eq!(result, json!({"error":"task_unavailable"}));
    }
    let job = third
        .tool(
            "exec",
            json!({"host_id":id,"command":"printf ready; sleep 12","background":true}),
        )
        .await?;
    timeout(Duration::from_secs(5), async {
        while third
            .tool("get_task", json!({"task_id":job["task_id"]}))
            .await?["stdout"]
            != "ready"
        {
            sleep(Duration::from_millis(25)).await;
        }
        Ok::<_, anyhow::Error>(())
    })
    .await??;
    vault.revoke_mcp_client(b.id)?;
    timeout(Duration::from_secs(6), async {
        while !vault
            .recent_activity()?
            .iter()
            .any(|r| r.client == b.id && r.error.as_deref() == Some("cancelled"))
        {
            sleep(Duration::from_millis(25)).await;
        }
        Ok::<_, anyhow::Error>(())
    })
    .await??;
    assert_eq!(third.post().send().await?.status(), 401);
    assert_eq!(
        first
            .tool("get_task", json!({"task_id":x["task_id"]}))
            .await?["stdout"],
        "first"
    );
    vault.grant_mcp(
        a.id,
        &vault.mcp_targets()?,
        &Policy {
            access: Access::ReadOnly,
            ..Default::default()
        },
    )?;
    assert_eq!(first.tool("exec", query).await?["outcome"], "success");
    let denied = second
        .tool(
            "exec",
            json!({"host_id":id,"command":"printf hi; sleep 0; true"}),
        )
        .await?;
    assert_eq!(denied["error"], "read_only");
    listener.shutdown().await;
    Ok(())
}
