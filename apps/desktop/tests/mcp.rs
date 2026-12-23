#[cfg(unix)]
#[path = "support/mcp_chain.rs"]
mod chain;
#[path = "support/mcp_http.rs"]
mod http;
#[cfg(unix)]
#[path = "support/mcp_isolation.rs"]
mod isolation;
#[cfg(unix)]
#[path = "support/openssh.rs"]
mod openssh;
#[cfg(unix)]
#[path = "support/mcp_recovery.rs"]
mod recovery;
#[cfg(unix)]
#[path = "support/mcp_upload.rs"]
mod upload;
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

    #[cfg(unix)]
    async fn wait_task(&mut self, id: &Value, ready: impl Fn(&Value) -> bool) -> Result<Value> {
        timeout(Duration::from_secs(6), async {
            loop {
                let task = self.tool("get_task", json!({"task_id":id})).await?;
                if ready(&task) {
                    return Ok(task);
                }
                anyhow::ensure!(task.get("outcome").is_none(), "unexpected result: {task}");
                sleep(Duration::from_millis(25)).await;
            }
        })
        .await?
    }

    #[cfg(unix)]
    async fn check_result(&mut self, vault: &Vault, result: &Value) -> Result<()> {
        let id = result["task_id"].as_u64().unwrap();
        let list = self.tool("list_tasks", json!({})).await?;
        let summary = list["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|task| task["task_id"] == id)
            .context("missing summary")?;
        let detail = self.tool("get_task", json!({"task_id":id})).await?;
        for key in [
            "status",
            "outcome",
            "exit_code",
            "error",
            "duration_ms",
            "retry_safe",
            "cancel_requested",
        ] {
            assert_eq!(summary.get(key), result.get(key), "list_tasks: {key}");
            assert_eq!(detail.get(key), result.get(key), "get_task: {key}");
        }
        assert!(summary.get("stdout").is_none() && summary.get("stderr").is_none());
        let audit = vault.recent_activity()?.remove(0);
        assert_eq!(result["outcome"], audit.outcome);
        assert_eq!(result["exit_code"], json!(audit.exit_code));
        assert_eq!(result["error"], json!(audit.error));
        Ok(())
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
fn ssh_profile(user: String, key: &Path, port: u16) -> HostProfile {
    HostProfile {
        label: "Isolated".into(),
        group: String::new(),
        agent_forwarding: false,
        host_chain: Vec::new(),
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
    }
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
    let profile = ssh_profile(user, &key, port);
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
    // NO desktop monitor here. Both restricted modes must run the same
    // controlled diagnostics, without falling through to unrestricted exec.
    for (access, expected) in [
        (Access::ReadOnly, "read_only"),
        (Access::AskBeforeChanges, "approval_required"),
    ] {
        let restricted = Policy {
            access,
            ..Default::default()
        };
        vault.grant_mcp(client.id, &targets, &restricted)?;
        let query = json!({"host_id":id,"command":"uname -s | head -n 1"});
        let result = agent.tool("exec", query).await?;
        assert_eq!(result["outcome"], "success", "{result}");
        assert!(!result["stdout"].as_str().unwrap().trim().is_empty());
        let batch = "set -e; echo begin\nif test -f /etc/hosts; then (echo nginx; echo java) | grep -E 'nginx|httpd'; else false; fi\nfalse || echo end";
        let result = agent
            .tool("exec", json!({"host_id":id, "command":batch}))
            .await?;
        assert_eq!(result["stdout"], "begin\nnginx\nend\n", "{result}");
        assert_eq!(result["exit_code"], 0);
        let mixed = "echo begin; if false; then systemctl restart nginx; fi";
        let result = agent
            .tool("exec", json!({"host_id":id,"command":mixed}))
            .await?;
        assert_eq!(result["error"], expected, "{result}");
        assert!(result.get("exit_code").is_none());
        assert_eq!(agent.tool("exec", run.clone()).await?["error"], expected);
    }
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
    let unavailable = agent.tool("exec", run.clone()).await?;
    assert_eq!(unavailable["error"], "approval_required");
    assert_eq!(unavailable["outcome"], "not_executed");
    agent.check_result(&vault, &unavailable).await?;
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
                        let detail = job.approval_detail.as_ref().unwrap();
                        assert_eq!(detail.reason, ipc::ApprovalReason::EveryCommand);
                        assert!(detail.risks.iter().any(|risk| {
                            &job.approval.as_ref().unwrap()[risk.range.clone()] == "exit 7"
                        }));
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
            assert_eq!(answer["status"], "completed");
            assert_eq!(answer["outcome"], "nonzero_exit", "{answer}");
            assert_eq!(answer["exit_code"], 7, "{answer}");
            assert_eq!(answer["stdout"], "hello");
            assert_eq!(answer["stderr"], "err");
        } else {
            assert_eq!(answer["status"], "failed");
            assert_eq!(answer["outcome"], "not_executed");
            assert_eq!(answer["error"], "approval_denied");
        }
        agent.check_result(&vault, &answer).await?;
        assert!(vault.recent_activity()?[0].log.is_none());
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
    let ran = agent.tool("run_snippet", script.clone()).await?;
    assert_eq!(ran["stdout"], "snippet");
    assert_eq!(ran["outcome"], "success");
    assert_eq!(ran["exit_code"], 0);
    agent.check_result(&vault, &ran).await?;
    vault.save_snippet(Some(snippet), "Allowed", "printf changed")?;
    assert_eq!(
        agent.tool("run_snippet", script).await?["error"],
        "snippet_not_authorized"
    );
    let root = dir.path().join("share");
    std::fs::create_dir(&root)?;
    let root = root.canonicalize()?;
    {
        let repo = dir.path().join("inspections");
        std::fs::create_dir(&repo)?;
        let repo = repo.canonicalize()?;
        std::fs::write(repo.join("app.log"), b"abc")?;
        std::os::unix::fs::symlink(&root, repo.join("link"))?;
        let mut scoped = Policy {
            access: Access::ReadOnly,
            files: Files::Read,
            root: repo.to_string_lossy().into_owned(),
            ..Default::default()
        };
        vault.grant_mcp(client.id, &targets, &scoped)?;
        let query = |cmd: &str| json!({"host_id":id,"command":cmd});
        let command = format!(
            "cd '{}'; pwd; ls -lah; stat -c '%n %s' app.log; sha256sum app.log; md5sum app.log",
            repo.display()
        );
        let result = agent.tool("exec", query(&command)).await?;
        assert_eq!(result["exit_code"], 0, "{result}");
        let stdout = result["stdout"].as_str().unwrap();
        assert!(stdout.starts_with(&scoped.root));
        assert!(stdout.contains("app.log 3\n"));
        assert!(
            stdout.contains(
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  app.log"
            )
        );
        assert!(stdout.contains("900150983cd24fb0d6963f7d28e17f72  app.log"));
        let command = "find . -maxdepth 2 -type f -name '*.log'; if test -f absent; then cat absent; else sed -n '1p' app.log; awk '{print $1}' app.log; fi";
        let result = agent.tool("exec", query(command)).await?;
        assert_eq!(result["stdout"], "./app.log\nabcabc\n", "{result}");
        // One exec, two transports. An early SSH exit must not end the batch,
        // hide a later file error or bypass short-circuit/errexit semantics.
        for (command, expected, code) in [
            (
                "printf 'A'; cat app.log; printf 'B' | head -n 1; stat -c '%s' app.log",
                "AabcB3\n",
                0,
            ),
            (
                "false && cat absent || cat app.log; test -f absent || printf done",
                "abcdone",
                0,
            ),
            (
                "if false; then cat absent; else cat app.log; fi; if test -f app.log; then printf end; fi",
                "abcend",
                0,
            ),
            ("set -e; cat app.log; false; cat absent", "abc", 1),
            ("false; cat app.log; false", "abc", 1),
            ("printf start; test -e absent", "start", 1),
            (
                "test -f app.log && printf ok 2>/dev/null | grep ok && cat app.log",
                "ok\nabc",
                0,
            ),
            (
                "test -f absent && printf wrong 2>&1 || cat app.log",
                "abc",
                0,
            ),
            (
                "cat app.log && printf hidden >/dev/null; printf end",
                "abcend",
                0,
            ),
            (
                "cat app.log; echo ok | sort | uniq\nprintf done 2>/dev/null",
                "abcok\ndone",
                0,
            ),
        ] {
            let result = agent.tool("exec", query(command)).await?;
            assert_eq!(result["stdout"], expected, "{command}: {result}");
            assert_eq!(result["exit_code"], code, "{command}: {result}");
        }
        let result = agent
            .tool(
                "exec",
                query("printf start; cat link/file; printf forbidden"),
            )
            .await?;
        assert_eq!(result["error"], "symlink_denied", "{result}");
        assert_eq!(result["stdout"], "start", "{result}");
        assert!(result.get("exit_code").is_none(), "{result}");
        let result = agent
            .tool("exec", query("printf start; cat app.log; touch forbidden"))
            .await?;
        assert_eq!(result["error"], "read_only", "{result}");
        assert!(result.get("stdout").is_none(), "{result}");
        let result = agent.tool("exec", query("cat link/file")).await?;
        assert_eq!(result["error"], "symlink_denied", "{result}");
        for denied in [
            "cat ../outside",
            "cat app.log; touch forbidden",
            "git status",
        ] {
            let result = agent.tool("exec", query(denied)).await?;
            assert_eq!(result["error"], "read_only", "{result}");
        }
        assert!(!repo.join("forbidden").exists());
        scoped.access = Access::AskBeforeChanges;
        vault.grant_mcp(client.id, &targets, &scoped)?;
        let result = agent
            .tool(
                "exec",
                query("printf 'before:'; cat app.log; printf ':after'"),
            )
            .await?;
        assert_eq!(result["stdout"], "before:abc:after", "{result}");
        // No Jev settings and no approval monitor. Even the first built-in
        // step must wait for review of the original command.
        let result = agent
            .tool(
                "exec",
                query("printf start; grep -c abc app.log; vmstat 1 3"),
            )
            .await?;
        assert_eq!(result["error"], "approval_required", "{result}");
        assert_eq!(result["outcome"], "not_executed", "{result}");
        assert_eq!(result["stdout"], "", "{result}");
        scoped.access = Access::ReadOnly;
        let git = |args: &[&str]| {
            std::process::Command::new("git")
                .current_dir(&repo)
                .args(args)
                .status()
        };
        assert!(git(&["init", "-q"])?.success());
        scoped.queries.git = true;
        vault.grant_mcp(client.id, &targets, &scoped)?;
        let result = agent.tool("exec", query("git status --short")).await?;
        assert_eq!(result["exit_code"], 0, "{result}");
        assert!(result["stdout"].as_str().unwrap().contains("app.log"));
        assert!(git(&["config", "filter.test.clean", "false"])?.success());
        let result = agent.tool("exec", query("git status --short")).await?;
        assert_eq!(result["exit_code"], 125, "{result}");
    }
    policy.access = Access::AskBeforeChanges;
    policy.files = Files::Write;
    policy.root = root.to_string_lossy().into();
    policy.logs = true;
    vault.grant_mcp(client.id, &targets, &policy)?;
    let monitor = Monitor::start(
        ipc::socket_path(&path),
        vault.mcp_control_key()?,
        &tokio::runtime::Handle::current(),
    )?;
    upload::review_writes(&mut agent, &monitor, id, &root).await?;
    policy.access = Access::Full;
    vault.grant_mcp(client.id, &targets, &policy)?;
    upload::local_upload(&mut agent, &monitor, &vault, id, &root, &token).await?;
    // Desktop can leave in the middle of a task and reattach later.
    let pending = agent
        .tool(
            "exec",
            json!({"host_id":id,"command":"sleep 2; printf survived","background":true}),
        )
        .await?;
    let pending_id = pending["task_id"].as_u64().unwrap();
    assert!(pending.get("outcome").is_none());
    assert!(pending.get("exit_code").is_none());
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
            assert_eq!(task["outcome"], "success");
            assert_eq!(task["exit_code"], 0);
            agent.check_result(&vault, &task).await?;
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
    let task = agent
        .tool(
            "exec",
            json!({"host_id":id,"command":"exit 23","background":true}),
        )
        .await?;
    let result = agent
        .wait_task(&task["task_id"], |r| r.get("outcome").is_some())
        .await?;
    assert_eq!(result["status"], "completed");
    assert_eq!(result["outcome"], "nonzero_exit");
    assert_eq!(result["exit_code"], 23);
    let late = agent
        .tool("cancel_task", json!({"task_id":task["task_id"]}))
        .await?;
    assert_eq!(late["cancelled"], false);
    assert_eq!(late["cancellation"], "already_finished");
    assert_eq!(late["task"]["exit_code"], 23);
    agent.check_result(&vault, &result).await?;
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
            json!({"host_id":id,"command":"printf before; printf warning >&2; sleep 5","background":true}),
        )
        .await?;
    let task_id = &task["task_id"];
    agent
        .wait_task(task_id, |r| {
            r["stdout"] == "before" && r["stderr"] == "warning"
        })
        .await?;
    let request = json!({"task_id":task_id});
    let ack = agent.tool("cancel_task", request.clone()).await?;
    assert_eq!(ack["cancelled"], true);
    assert_eq!(ack["cancellation"], "requested");
    assert_eq!(ack["task"]["cancel_requested"], true);
    let cancelled = agent
        .wait_task(task_id, |r| r.get("outcome").is_some())
        .await?;
    assert_eq!(cancelled["error"], "cancelled");
    assert_eq!(cancelled["outcome"], "unknown");
    assert_eq!(cancelled["retry_safe"], false);
    assert_eq!(cancelled["stdout"], "before");
    assert_eq!(cancelled["stderr"], "warning");
    let again = agent.tool("cancel_task", request).await?;
    assert_eq!(again["cancelled"], false);
    assert_eq!(again["cancellation"], "already_finished");
    assert_eq!(again["task"]["error"], "cancelled");
    agent.check_result(&vault, &cancelled).await?;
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
    let meta =
        json!({"threadId":"isolated-thread","x-codex-turn-metadata":{"turn_id":"isolated-turn"}});
    agent
        .request(
            "tools/call",
            json!({"name":"list_hosts","arguments":{"task_name":"Check deployment"},"_meta":meta}),
        )
        .await?;
    let recorded_result = agent
        .request(
            "tools/call",
            json!({"name":"exec","arguments":run,"_meta":meta}),
        )
        .await?["structuredContent"]
        .clone();
    let latest = vault.recent_activity()?.remove(0);
    let context = latest.task.context("missing task context")?;
    assert!(context.group.is_some());
    assert_eq!(context.name.as_deref(), Some("Check deployment"));
    assert_eq!(Some(context.job), recorded_result["task_id"].as_u64());
    assert_eq!(latest.command.as_deref(), run["command"].as_str());
    assert_eq!(recorded_result["stdout"], "hello");
    agent.check_result(&vault, &recorded_result).await?;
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
    assert_eq!(timed["outcome"], "unknown");
    assert!(timed.get("exit_code").is_none());
    agent.check_result(&vault, &timed).await?;
    let timeout_audit = vault.mcp_history(None)?.remove(0);
    assert_eq!(timeout_audit.outcome, "unknown");
    assert_eq!(timeout_audit.error.as_deref(), Some("timed_out"));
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
