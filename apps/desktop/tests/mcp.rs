#[cfg(unix)]
#[path = "support/openssh.rs"]
mod openssh;
use anyhow::{Context, Result};
use serde_json::{Value, json};
use std::{path::Path, process::Stdio, time::Duration};
#[cfg(unix)]
use terust_automation::ipc::Action;
use terust_automation::ipc::{self, Monitor};
#[cfg(unix)]
use terust_model::{Authentication, Endpoint, HostProfile, KnownHosts, SshTarget};
use terust_vault::Vault;
#[cfg(unix)]
use terust_vault::mcp::{Access, Files, Policy};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout, Command},
    time::{sleep, timeout},
};

// Keychain ACLs are executable-specific. Like the shipped app, both processes
// must run the same executable, otherwise macOS asks for cross-app access.
#[cfg(unix)]
#[test]
fn stdio_child() {
    let Ok(dir) = std::env::var("TERUST_TEST_MCP_DIR") else {
        return;
    };
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let result = runtime.block_on(terust_mcp::run(
        &Path::new(&dir).join("vault.sqlite3"),
        vec!["mcp".into()],
    ));
    runtime.shutdown_timeout(Duration::from_millis(100));
    if let Err(e) = result {
        eprintln!("{e}");
    }
}
struct TestClient {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    seq: u32,
}
impl TestClient {
    async fn start(dir: &Path, token: &str) -> Result<Self> {
        #[cfg(unix)]
        let mut command = Command::new(std::env::current_exe()?);
        #[cfg(unix)]
        command
            .args(["--exact", "stdio_child", "--nocapture"])
            .env("TERUST_TEST_MCP_DIR", dir);
        #[cfg(windows)]
        let mut command = Command::new(env!("CARGO_BIN_EXE_terust"));
        #[cfg(windows)]
        command.arg("mcp").env("TERUST_DATA_DIR", dir);
        let mut child = command
            .env("TERUST_MCP_TOKEN", token)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()?;
        let mut client = Self {
            input: child.stdin.take().unwrap(),
            output: BufReader::new(child.stdout.take().unwrap()),
            child,
            seq: 0,
        };
        let init=client.request("initialize",json!({"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"untrusted","version":"1"}})).await?;
        assert_eq!(init["serverInfo"]["name"], "terust");
        client
            .send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}))
            .await?;
        Ok(client)
    }
    async fn send(&mut self, message: Value) -> Result<()> {
        self.input
            .write_all(format!("{message}\n").as_bytes())
            .await?;
        Ok(())
    }
    async fn request(&mut self, method: &str, params: Value) -> Result<Value> {
        self.seq += 1;
        self.send(json!({"jsonrpc":"2.0","method":method,"id":self.seq,"params":params}))
            .await?;
        let mut line = String::new();
        loop {
            line.clear();
            anyhow::ensure!(
                timeout(Duration::from_secs(12), self.output.read_line(&mut line))
                    .await
                    .with_context(|| format!("Timed out waiting for {method} #{}", self.seq))??
                    > 0,
                "MCP closed before {method}"
            );
            if line.starts_with('{') {
                break;
            }
        }
        let reply: Value = serde_json::from_str(&line).context("Expected one JSON-RPC message")?;
        assert_eq!(reply["id"], self.seq);
        assert!(reply.get("error").is_none(), "{reply}");
        Ok(reply["result"].clone())
    }
    async fn tool(&mut self, op: &str, args: Value) -> Result<Value> {
        let v = self
            .request("tools/call", json!({"name":op,"arguments":args}))
            .await?;
        Ok(v["structuredContent"].clone())
    }
}
#[cfg(target_os = "macos")]
struct Cleanup(String);
#[cfg(target_os = "macos")]
impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = security_framework::passwords::delete_generic_password(
            "dev.terust.vault-encryption",
            &self.0,
        );
    }
}

#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn windows_stdio_and_named_pipe_share_the_dpapi_vault() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().join("工作区 local");
    std::fs::create_dir(&root)?;
    let path = root.join("vault.sqlite3");
    let vault = Vault::open(&path)?;
    vault.enable_mcp(true)?;
    let client = vault.add_mcp_client("QA")?;
    let token = vault.mcp_token(&client)?;
    let runtime = tokio::runtime::Handle::current();
    let start = || Monitor::start(ipc::socket_path(&path), vault.mcp_control_key()?, &runtime);
    let monitor = start()?;
    assert!(start().is_err());
    let mut one = TestClient::start(&root, &token).await?;
    let mut two = TestClient::start(&root, &token).await?;
    timeout(Duration::from_secs(10), async {
        while monitor.reports().len() != 2 {
            sleep(Duration::from_millis(50)).await;
        }
    })
    .await?;
    assert!(monitor.reports().iter().all(|(_, r)| r.client == client.id));
    assert_eq!(one.tool("list_hosts", json!({})).await?["hosts"], json!([]));
    let cli = Command::new(env!("CARGO_BIN_EXE_terust"))
        .args(["hosts", "list"])
        .env("TERUST_DATA_DIR", &root)
        .env("TERUST_MCP_TOKEN", token.as_str())
        .output()
        .await?;
    assert!(cli.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&cli.stdout)?["hosts"],
        json!([])
    );
    vault.revoke_mcp_client(client.id)?;
    for child in [&mut one.child, &mut two.child] {
        timeout(Duration::from_secs(8), child.wait()).await??;
    }
    Ok(())
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[cfg_attr(target_os = "linux", ignore = "requires a disposable Secret Service")]
async fn stdio_ssh_approval_isolation_and_revocation() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("vault.sqlite3");
    let vault = Vault::open(&path)?;
    let user = std::env::var("USER")?;
    let key = dir.path().join("identity");
    openssh::key(&key, "")?;
    let (_server, port) =
        openssh::start_openssh(dir.path(), &user, "Subsystem sftp internal-sftp").await?;
    let profile = HostProfile {
        label: "Isolated".into(),
        group: String::new(),
        agent_forwarding: false,
        ssh_theme: None,
        telnet: None,
        backspace: Default::default(),
        target: SshTarget {
            username: user,
            auth: Authentication::PrivateKey {
                path: key.to_string_lossy().into(),
            },
            endpoint: Endpoint {
                address: "127.0.0.1".into(),
                port,
            },
        },
    };
    let id = vault.save(None, &profile)?.0;
    let pin = russh::keys::load_public_key(dir.path().join("server.pub"))?
        .fingerprint(russh::keys::HashAlg::Sha256)
        .to_string();
    vault.trust(&profile.target.endpoint, &pin)?;
    let config_path = dir.path().join("config.toml");
    let client = terust_mcp::config::CodexPlan::automatic(&config_path, &vault)?.apply(&vault)?;
    #[cfg(target_os = "macos")]
    let _cleanup = Cleanup(rusqlite::Connection::open(&path)?.query_row(
        "SELECT account FROM vault_key",
        [],
        |r| r.get(0),
    )?);
    let token = vault.mcp_token(&client)?;
    assert!(std::fs::read_to_string(&config_path)?.contains(token.as_str()));
    let mut agent = TestClient::start(dir.path(), &token).await?;
    let tools = agent.request("tools/list", json!({})).await?;
    assert_eq!(tools["tools"].as_array().unwrap().len(), 28);
    assert_eq!(
        agent.tool("list_hosts", json!({})).await?["hosts"],
        json!([])
    );
    let run = json!({"host_id":id,"command":"printf hello; printf err >&2; exit 7"});
    assert_eq!(
        agent.tool("exec", run.clone()).await?["error"],
        "host_not_authorized"
    );
    let targets = vault.mcp_targets()?;
    let mut policy = Policy {
        access: Access::Ask,
        ..Default::default()
    };
    vault.grant_mcp(client.id, &targets, &policy)?;
    let info = agent.tool("get_host", json!({"host_id":id})).await?;
    assert_eq!(info["label"], "Isolated");
    assert!(!info.to_string().contains("identity"));
    assert_eq!(
        agent.tool("list_groups", json!({})).await?["groups"],
        json!([])
    );
    assert_eq!(agent.tool("list_tags", json!({})).await?["tags"], json!([]));
    assert_eq!(
        agent.tool("open_session", json!({"host_id":id})).await?["error"],
        "full_access_required"
    );
    assert_eq!(
        agent.tool("exec", run.clone()).await?["error"],
        "approval_required"
    );
    let monitor = Monitor::start(
        ipc::socket_path(&path),
        vault.mcp_control_key()?,
        &tokio::runtime::Handle::current(),
    )?;
    let mut reviewed = 0;
    for allow in [false, true] {
        let pending = agent.tool("exec", run.clone());
        let approve = async {
            for _ in 0..90 {
                for (peer, report) in monitor.reports() {
                    assert_eq!(report.label, "Codex");
                    if let Some(job) = report
                        .jobs
                        .iter()
                        .find(|j| j.approval.is_some() && j.id > reviewed)
                    {
                        reviewed = job.id;
                        assert!(job.approval.as_ref().unwrap().contains("printf hello"));
                        monitor.send(
                            peer,
                            if allow {
                                Action::Allow(job.id)
                            } else {
                                Action::Deny(job.id)
                            },
                        );
                        return;
                    }
                }
                sleep(Duration::from_millis(50)).await;
            }
            panic!("missing request")
        };
        let (answer, ()) = tokio::join!(pending, approve);
        let answer = answer?;
        if allow {
            assert_eq!(answer["exit_code"], 7, "{answer}");
            assert_eq!(answer["stdout"], "hello");
            assert_eq!(answer["stderr"], "err");
        } else {
            assert_eq!(answer["error"], "approval_denied");
        }
    }
    drop(monitor);
    assert!(!vault.has_logs()?);
    let snippet = vault.save_snippet(None, "Allowed", "printf snippet")?;
    policy.access = Access::SnippetsOnly;
    policy.allow_snippet(&vault.snippets()?[0]);
    vault.grant_mcp(client.id, &targets, &policy)?;
    assert_eq!(
        agent.tool("list_snippets", json!({"host_id":id})).await?["snippets"][0]["id"],
        snippet
    );
    assert_eq!(
        agent
            .tool("get_snippet", json!({"host_id":id,"snippet_id":snippet}))
            .await?["script"],
        "printf snippet"
    );
    assert_eq!(
        agent.tool("exec", run.clone()).await?["error"],
        "execution_not_authorized"
    );
    let script = json!({"host_id":id,"snippet_id":snippet});
    assert_eq!(
        agent.tool("run_snippet", script.clone()).await?["stdout"],
        "snippet"
    );
    vault.save_snippet(Some(snippet), "Allowed", "printf changed")?;
    assert_eq!(
        agent.tool("run_snippet", script).await?["error"],
        "snippet_not_authorized"
    );
    let root = dir.path().join("share");
    std::fs::create_dir(&root)?;
    let root = root.canonicalize()?;
    policy.access = Access::Full;
    policy.files = Files::Write;
    policy.root = root.to_string_lossy().into();
    policy.logs = true;
    vault.grant_mcp(client.id, &targets, &policy)?;
    // Desktop can leave in the middle of a task and reattach later.
    let monitor = Monitor::start(
        ipc::socket_path(&path),
        vault.mcp_control_key()?,
        &tokio::runtime::Handle::current(),
    )?;
    let pending = agent
        .tool(
            "exec",
            json!({"host_id":id,"command":"sleep 2; printf survived","background":true}),
        )
        .await?;
    let pending_id = pending["task_id"].as_u64().unwrap();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(6);
    loop {
        if monitor.reports().iter().any(|(_, r)| {
            r.jobs
                .iter()
                .any(|j| j.id == pending_id && j.status == "running")
        }) {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "missing active task"
        );
        sleep(Duration::from_millis(40)).await;
    }
    drop(monitor);
    let mut renamed = profile.clone();
    renamed.label = "Renamed while running".into();
    vault.save(Some(terust_model::HostId(id)), &renamed)?;
    loop {
        let task = agent
            .tool("get_task", json!({"task_id":pending_id}))
            .await?;
        if task["status"] == "completed" {
            assert_eq!(task["stdout"], "survived");
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "task lost on Desktop shutdown"
        );
        sleep(Duration::from_millis(100)).await;
    }
    let completed = vault.recent_activity()?.remove(0);
    assert_eq!(completed.host_label.as_deref(), Some("Isolated"));
    let file = root.join("test.txt");
    let write = agent
        .tool(
            "write_file",
            json!({"host_id":id,"path":file,"text":"sample"}),
        )
        .await?;
    assert_eq!(write["written"], 6, "{write}");
    assert_eq!(
        agent
            .tool("file_stat", json!({"host_id":id,"path":file}))
            .await?["size"],
        6
    );
    assert_eq!(
        agent
            .tool("list_directory", json!({"host_id":id,"path":root}))
            .await?["entries"][0]["name"],
        "test.txt"
    );
    let large = root.join("large");
    std::fs::create_dir(&large)?;
    for n in 0..500 {
        std::fs::File::create(large.join(n.to_string()))?;
    }
    for truncated in [false, true] {
        if truncated {
            std::fs::File::create(large.join("extra"))?;
        }
        let listing = agent
            .tool("list_directory", json!({"host_id":id,"path":large}))
            .await?;
        assert_eq!(listing["truncated"], truncated);
        let entries = listing["entries"].as_array().unwrap();
        assert_eq!(entries.len(), 500);
        assert!(
            entries
                .iter()
                .all(|e| e["directory"] == false && e["symlink"] == false && e["size"] == 0)
        );
    }
    std::os::unix::fs::symlink(&large, root.join("linked-directory"))?;
    for (path, reason) in [
        (root.join("linked-directory"), "symlink_denied"),
        (root.join("../"), "outside_directory"),
    ] {
        assert_eq!(
            agent
                .tool("list_directory", json!({"host_id":id,"path":path}))
                .await?["error"],
            reason
        );
    }
    let denied = agent
        .tool(
            "write_file",
            json!({"host_id":id,"path":file,"text":"blocked"}),
        )
        .await?;
    assert_eq!(denied["error"], "overwrite_required");
    assert_eq!(std::fs::read(&file)?, b"sample");
    let binary = root.join("data");
    assert_eq!(
        agent
            .tool(
                "upload_file",
                json!({"host_id":id,"path":binary,"base64":"AAEC"})
            )
            .await?["written"],
        3
    );
    assert_eq!(
        agent
            .tool("download_file", json!({"host_id":id,"path":binary}))
            .await?["base64"],
        "AAEC"
    );
    assert_eq!(
        agent
            .tool(
                "rename_file",
                json!({"host_id":id,"path":binary,"destination":root.join("moved")})
            )
            .await?["renamed"],
        true
    );
    assert_eq!(
        agent
            .tool("read_file", json!({"host_id":id,"path":file}))
            .await?["text"],
        "sample"
    );
    assert_eq!(
        agent
            .tool(
                "read_file",
                json!({"host_id":id,"path":root.join("../identity")})
            )
            .await?["error"],
        "outside_directory"
    );
    let replaced = agent
        .tool(
            "write_file",
            json!({"host_id":id,"path":file,"overwrite":true,"text":"updated"}),
        )
        .await?;
    assert_eq!(replaced["written"], 7, "{replaced}");
    assert_eq!(std::fs::read(&file)?, b"updated");
    let replaced = agent
        .tool(
            "upload_file",
            json!({"host_id":id,"path":file,"overwrite":true,"base64":"AAEC"}),
        )
        .await?;
    assert_eq!(replaced["written"], 3, "{replaced}");
    assert_eq!(std::fs::read(&file)?, [0, 1, 2]);
    std::os::unix::fs::symlink(&key, root.join("link"))?;
    assert_eq!(
        agent
            .tool("read_file", json!({"host_id":id,"path":root.join("link")}))
            .await?["error"],
        "symlink_denied"
    );
    let task = agent
        .tool(
            "exec",
            json!({"host_id":id,"command":"sleep 3","background":true}),
        )
        .await?;
    let task = json!({"task_id":task["task_id"]});
    assert_eq!(
        agent.tool("cancel_task", task.clone()).await?["cancelled"],
        true
    );
    sleep(Duration::from_millis(100)).await;
    assert_eq!(agent.tool("get_task", task).await?["error"], "cancelled");
    assert_eq!(
        agent
            .tool(
                "exec",
                json!({"host_id":id,"command":"sleep 2","timeout":1})
            )
            .await?["error"],
        "timed_out"
    );
    let shell = agent.tool("open_session", json!({"host_id":id})).await?;
    assert_eq!(shell["status"], "running", "{shell}");
    let sid = shell["task_id"].as_u64().unwrap();
    let write = agent
        .tool(
            "session_write",
            json!({"task_id":sid,"input":"printf 'session-%s' 218\r"}),
        )
        .await?;
    assert_eq!(write["queued"], true);
    let mut echoed = false;
    for _ in 0..60 {
        let read = agent.tool("session_read", json!({"task_id":sid})).await?;
        if read["stdout"]
            .as_str()
            .is_some_and(|s| s.contains("session-218"))
        {
            echoed = true;
            break;
        }
        sleep(Duration::from_millis(50)).await;
    }
    assert!(echoed);
    assert_eq!(
        agent
            .tool("exec", json!({"host_id":id,"command":"printf independent"}))
            .await?["stdout"],
        "independent"
    );
    assert_eq!(
        agent.tool("close_session", json!({"task_id":sid})).await?["cancelled"],
        true
    );
    assert!(
        !agent.tool("list_tasks", json!({})).await?["tasks"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        agent.tool("disconnect", json!({"host_id":id})).await?["disconnected"],
        true
    );
    vault.save_desktop_preferences(r#"{"session_logs":true}"#)?;
    assert_eq!(agent.tool("exec", run).await?["stdout"], "hello");
    let logs = agent.tool("list_logs", json!({"host_id":id})).await?;
    let log = logs["logs"][0]["id"].as_i64().unwrap();
    let recorded = vault.session_output(log)?.unwrap();
    assert!(recorded.starts_with("$ printf hello"));
    assert!(recorded.contains("\nhello\nerr"));
    let latest = vault.mcp_history(None)?.remove(0);
    let (snapshot, transcript) = vault.mcp_transcript(&latest)?.unwrap();
    assert_eq!(latest.outcome, "nonzero_exit");
    assert!(snapshot.detail.contains("Exit code 7"));
    assert_eq!(recorded, transcript);
    assert_eq!(
        agent
            .tool(
                "bookmark_log",
                json!({"host_id":id,"log_id":log,"saved":true})
            )
            .await?["updated"],
        true
    );
    // Push the bookmark beyond the activity window without creating more content.
    rusqlite::Connection::open(&path)?.execute(
        "WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<1001)
         INSERT INTO mcp_audit(client,host,grant_id,operation,outcome,duration)
         SELECT ?1,?2,?3,'exec','completed',1 FROM n",
        rusqlite::params![client.id, id, latest.grant_id],
    )?;
    assert!(
        vault
            .mcp_history(Some(latest.grant_id))?
            .iter()
            .all(|a| a.log.is_none())
    );
    let older = agent
        .tool("list_logs", json!({"host_id":id,"cursor":0}))
        .await?;
    assert_eq!(older["logs"][0]["id"], log);
    assert_eq!(older["logs"][0]["saved"], true);
    assert_eq!(older["next_cursor"], Value::Null);
    assert_eq!(
        agent
            .tool("list_logs", json!({"host_id":id,"cursor":log}))
            .await?["logs"],
        json!([])
    );
    assert_eq!(
        agent
            .tool(
                "bookmark_log",
                json!({"host_id":id,"log_id":log,"saved":true})
            )
            .await?["updated"],
        true
    );
    assert_eq!(
        agent
            .tool(
                "comment_log",
                json!({"host_id":id,"log_id":log,"comment":"Note"})
            )
            .await?["updated"],
        true
    );
    assert_eq!(vault.session_logs()?[0].info.comment, "Note");
    let timed = agent
        .tool(
            "exec",
            json!({"host_id":id,"command":"printf partial; sleep 3","timeout":1}),
        )
        .await?;
    assert_eq!(timed["error"], "timed_out");
    let timeout_audit = vault.mcp_history(None)?.remove(0);
    assert_eq!(timeout_audit.outcome, "timed_out");
    let (_, partial) = vault.mcp_transcript(&timeout_audit)?.unwrap();
    assert!(partial.starts_with("$ printf partial; sleep 3\n"));
    assert!(partial.ends_with("partial"));
    assert!(
        agent
            .tool("get_log", json!({"host_id":id,"log_id":log}))
            .await?["output"]
            .as_str()
            .unwrap()
            .contains("hello")
    );
    let other = vault.add_mcp_client("Other")?;
    // A new grant still requires reviewing the renamed host, even though
    // existing jobs and sessions survive the cosmetic edit.
    assert!(vault.grant_mcp(other.id, &targets, &policy).is_err());
    vault.grant_mcp(other.id, &vault.mcp_targets()?, &policy)?;
    let mut peer = TestClient::start(dir.path(), &vault.mcp_token(&other)?).await?;
    assert_eq!(
        peer.tool("get_log", json!({"host_id":id,"log_id":log}))
            .await?["error"],
        "log_not_authorized"
    );
    assert_eq!(
        peer.tool("get_connection_status", json!({"host_id":id}))
            .await?["connected"],
        false
    );
    assert_eq!(
        agent
            .tool("get_connection_status", json!({"host_id":id}))
            .await?["connected"],
        true
    );
    vault.save_with_password(
        Some(terust_model::HostId(id)),
        &renamed,
        Some("rotated test password"),
    )?;
    assert_eq!(
        agent
            .tool("get_connection_status", json!({"host_id":id}))
            .await?["connected"],
        false
    );
    vault.revoke_mcp_client(client.id)?;
    timeout(Duration::from_secs(4), agent.child.wait()).await??;
    assert_eq!(
        peer.tool("exec", json!({"host_id":id,"command":"printf independent"}))
            .await?["stdout"],
        "independent"
    );
    drop(peer.input);
    timeout(Duration::from_secs(4), peer.child.wait()).await??;
    Ok(())
}
