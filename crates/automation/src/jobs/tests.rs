use super::*;
use terust_model::{HostProfile, SshTarget};

pub(crate) fn fixture() -> Result<(Arc<Session>, i64)> {
    let vault = Vault::open(std::path::Path::new(":memory:"))?;
    let profile = HostProfile {
        label: "Test".into(),
        group: String::new(),
        agent_forwarding: false,
        host_chain: Vec::new(),
        ssh_theme: None,
        backspace: Default::default(),
        telnet: None,
        target: SshTarget {
            username: "test".into(),
            auth: Authentication::Password,
            endpoint: Endpoint {
                address: "fixture.invalid".into(),
                port: 22,
            },
        },
    };
    let id = vault.save(None, &profile)?.0;
    vault.trust(&profile.target.endpoint, "pin")?;
    vault.enable_mcp(true)?;
    let client = vault.add_mcp_client("test")?;
    let policy = Policy {
        access: Access::Ask,
        ..Default::default()
    };
    vault.grant_mcp(client.id, &vault.mcp_targets()?, &policy)?;
    let owner = Session::new(vault.clone(), &vault.mcp_token(&client)?)?;
    owner.online.store(true, Ordering::Release);
    Ok((owner, id))
}

#[test]
fn retry_identity_tracks_the_remote_target_and_exact_command_within_one_group() {
    let session = SessionId([1; 16]);
    let group = [2; 32];
    let upload = Operation::WriteFile(None);
    let first = json!({"path":"/app","local_path":"/missing"});
    let retry = json!({"path":"/app","local_path":"/rebuilt"});
    let key = upload.retry_key(session, &group, &first);
    assert!(key.is_some());
    assert_eq!(key, upload.retry_key(session, &group, &retry));
    assert_ne!(
        key,
        upload.retry_key(session, &group, &json!({"path":"/other"}))
    );
    assert_ne!(key, upload.retry_key(session, &[3; 32], &first));
    assert_ne!(key, upload.retry_key(SessionId([4; 16]), &group, &first));
    let command =
        |cmd: &str| Operation::Command(cmd.into(), vec![]).retry_key(session, &group, &Value::Null);
    assert_eq!(command("build"), command("build"));
    assert_ne!(command("build"), command("build\ncheck"));
}

#[tokio::test(start_paused = true)]
async fn approval_metadata_tracks_the_exact_request_and_expires_with_it() -> Result<()> {
    let (owner, host) = fixture()?;
    let code = "echo '检查'\nif false; then systemctl restart web; fi\npwd";
    let snippet = owner.vault.save_snippet(None, "Service", code)?;
    let mut p = Policy {
        access: Access::AskBeforeChanges,
        ..Default::default()
    };
    p.allow_snippet(&owner.vault.snippets()?[0]);
    owner
        .vault
        .grant_mcp(owner.client.id, &owner.vault.mcp_targets()?, &p)?;
    for (op, args, reason) in [
        (
            "exec",
            json!({"host_id":host,"command":code,"background":true}),
            ApprovalReason::Command,
        ),
        (
            "run_snippet",
            json!({"host_id":host,"snippet_id":snippet,"background":true}),
            ApprovalReason::SharedSnippet,
        ),
    ] {
        let pending = owner.call(op, args, CancellationToken::new()).await?;
        let id = pending["task_id"].as_u64().unwrap();
        tokio::task::yield_now().await;
        let job = owner.jobs.lock().unwrap()[&id].clone();
        let activity = job.activity(None);
        let request = activity.approval.unwrap();
        let prefix = if op == "exec" {
            ""
        } else {
            "Run shared snippet\n\n"
        };
        assert_eq!(
            request,
            format!("test@fixture.invalid:22\n\n{prefix}{code}")
        );
        let detail = activity.approval_detail.unwrap();
        assert_eq!(detail.reason, reason);
        assert_eq!(detail.risks.len(), 1);
        assert_eq!(detail.risks[0].kind, ipc::RiskKind::Service);
        assert_eq!(
            &request[detail.risks[0].range.clone()],
            "systemctl restart web"
        );
        assert!(job.summary().get("approval_detail").is_none());
        owner.control(Action::Deny(id));
        tokio::task::yield_now().await;
        let closed = job.activity(None);
        assert!(closed.approval.is_none() && closed.approval_detail.is_none());
        assert_eq!(job.summary()["error"], "approval_denied");
    }
    assert!(owner.slots.lock().unwrap().is_empty());
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn restricted_grants_cover_every_execution_path() -> Result<()> {
    let (owner, id) = fixture()?;
    let targets = owner.vault.mcp_targets()?;
    let snippet = owner.vault.save_snippet(None, "script", "printf test")?;
    let mut p = Policy {
        access: Access::ReadOnly,
        files: Files::Read,
        root: "/share".into(),
        logs: true,
        ..Default::default()
    };
    let save = |p: &Policy| owner.vault.grant_mcp(owner.client.id, &targets, p);
    save(&p)?;
    let grant = owner.grants()?.remove(0);
    let query = json!({"host_id":id, "command":"uptime; uname -m && id -un"});
    assert!(matches!(
        Operation::parse(&owner, &grant, "exec", &query)?,
        Operation::Query(_)
    ));
    for op in ["read_file", "file_stat", "list_directory", "download_file"] {
        assert!(matches!(
            Operation::parse(&owner, &grant, op, &json!({}))?,
            Operation::ReadFile
        ));
    }
    let snippet_args = json!({"host_id":id,"snippet_id":snippet});
    let requests = [
        (
            "exec",
            json!({"host_id":id,"command":"uname; systemctl restart nginx; echo done"}),
        ),
        (
            "exec",
            json!({"host_id":id,"command":"uname && custom-tool"}),
        ),
        ("run_snippet", snippet_args.clone()),
        (
            "write_file",
            json!({"host_id":id,"path":"/share/a","text":"data"}),
        ),
        (
            "upload_file",
            json!({"host_id":id,"path":"/share/a","base64":"YQ=="}),
        ),
        (
            "rename_file",
            json!({"host_id":id,"path":"/share/a","destination":"/share/b"}),
        ),
    ];
    for (op, args) in &requests {
        assert!(
            owner
                .call(op, args.clone(), CancellationToken::new())
                .await
                .is_err(),
            "{op}"
        );
    }
    for op in ["open_session", "bookmark_log", "comment_log"] {
        assert!(
            owner
                .call(op, json!({"host_id":id}), CancellationToken::new())
                .await
                .is_err()
        );
    }
    assert!(owner.jobs.lock().unwrap().is_empty());
    p.files = Files::Write;
    assert!(save(&p).is_err());
    p.files = Files::Read;
    p.allow_snippet(&owner.vault.snippets()?[0]);
    assert!(save(&p).is_err());
    p.files = Files::Write;
    p.access = Access::AskBeforeChanges;
    save(&p)?;
    let grant = owner.grants()?.remove(0);
    assert!(matches!(
        Operation::parse(&owner, &grant, "exec", &query)?,
        Operation::Query(_)
    ));
    assert!(Operation::parse(&owner, &grant, "open_session", &query).is_err());
    for (op, args) in requests {
        let result = owner.call(op, args, CancellationToken::new()).await?;
        assert_eq!(result["error"], "approval_expired", "{op}");
    }
    let invalid = json!({"host_id":id,"path":"/share/a","destination":"/outside"});
    let err = owner
        .call("rename_file", invalid, CancellationToken::new())
        .await
        .unwrap_err();
    assert_eq!(err.to_string(), "outside_directory");
    p.access = Access::Ask;
    save(&p)?;
    for (op, args) in [("exec", query), ("run_snippet", snippet_args)] {
        let result = owner.call(op, args, CancellationToken::new()).await?;
        assert_eq!(result["error"], "approval_expired");
    }
    assert!(owner.slots.lock().unwrap().is_empty());
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn local_upload_checks_grants_and_cannot_skip_or_outlive_approval() -> Result<()> {
    let (owner, id) = fixture()?;
    let source = std::env::temp_dir().join("upload.bin");
    let args = json!({"host_id":id,"local_path":source,"path":"/share/target"});
    let upload = |args| owner.call("upload_file", args, CancellationToken::new());
    assert_eq!(
        upload(args.clone()).await.unwrap_err().to_string(),
        "files_not_authorized"
    );
    owner.vault.grant_mcp(
        owner.client.id,
        &owner.vault.mcp_targets()?,
        &Policy {
            access: Access::Full,
            files: Files::Write,
            root: "/share".into(),
            ..Default::default()
        },
    )?;
    for (key, bad, error) in [
        ("path", "/shared/target", "outside_directory"),
        ("path", "/share/../target", "outside_directory"),
        ("local_path", "relative", "invalid_arguments"),
        ("local_path", "/tmp/file\nextra", "invalid_arguments"),
        ("base64", "AAEC", "invalid_arguments"),
    ] {
        let mut invalid = args.clone();
        invalid[key] = json!(bad);
        assert_eq!(upload(invalid).await.unwrap_err().to_string(), error);
    }
    owner.online.store(false, Ordering::Release);
    assert_eq!(upload(args.clone()).await?["error"], "approval_required");
    owner.online.store(true, Ordering::Release);
    assert_eq!(upload(args).await?["error"], "approval_expired");
    assert!(owner.slots.lock().unwrap().is_empty());
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn approval_expiry_never_dispatches_or_records_an_exit_code() -> Result<()> {
    let (owner, id) = fixture()?;
    let result = owner
        .call(
            "exec",
            json!({"host_id":id,"command":"exit 0"}),
            CancellationToken::new(),
        )
        .await?;
    assert!(owner.slots.lock().unwrap().is_empty());
    assert_eq!(result["status"], "failed");
    assert_eq!(result["outcome"], "not_executed");
    assert_eq!(result["error"], "approval_expired");
    assert!(result.get("exit_code").is_none());
    let audit = owner.vault.recent_activity()?.remove(0);
    assert_eq!(audit.outcome, "not_executed");
    assert_eq!(audit.error.as_deref(), Some("approval_expired"));
    assert!(audit.exit_code.is_none() && audit.log.is_none());
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn cancel_during_approval_is_idempotent_and_blocks_late_allow() -> Result<()> {
    let (owner, id) = fixture()?;
    let pending = owner
        .call(
            "exec",
            json!({"host_id":id,"command":"exit 0","background":true}),
            CancellationToken::new(),
        )
        .await?;
    tokio::task::yield_now().await;
    let id = pending["task_id"].as_u64().unwrap();
    let job = owner.jobs.lock().unwrap()[&id].clone();
    assert_eq!(job.summary()["status"], "awaiting_approval");
    let cancel = || job.command("cancel_task", &Value::Null);
    let first = cancel()?;
    assert_eq!(first["cancellation"], "requested");
    assert_eq!(first["task"]["finished"], false);
    let second = cancel()?;
    assert_eq!(second["cancellation"], "already_requested");
    assert_eq!(second["cancelled"], false);
    owner.control(Action::Allow(id));
    tokio::task::yield_now().await;
    let task = job.summary();
    assert_eq!(task["finished"], true);
    assert_eq!(task["error"], "cancelled");
    assert_eq!(task["outcome"], "not_executed");
    assert_eq!(cancel()?["cancellation"], "already_finished");
    assert!(owner.slots.lock().unwrap().is_empty());
    assert!(job.exec_event(ExecEvent::Dispatching).is_err());
    assert_eq!(owner.vault.recent_activity()?.len(), 1);
    Ok(())
}

#[test]
fn observed_exit_survives_interrupted_drain_and_output_is_frozen() -> Result<()> {
    let (owner, _) = fixture()?;
    let grant = owner.grants()?.remove(0);
    for (code, cause, outcome) in [
        (0, "timed_out", "success"),
        (7, "cancelled", "nonzero_exit"),
    ] {
        let job = Job::new(1, grant.clone(), "run_snippet", None, Default::default());
        job.exec_event(ExecEvent::Dispatching)?;
        job.exec_event(ExecEvent::Output {
            stderr: false,
            data: b"saved",
        })?;
        job.exec_event(ExecEvent::ExitStatus(code))?;
        if cause == "cancelled" {
            job.cancel();
        }
        job.finish(&owner, Err(anyhow::anyhow!(cause)));
        let task = job.command("get_task", &Value::Null)?;
        assert_eq!(task["status"], "completed");
        assert_eq!(task["outcome"], outcome);
        assert_eq!(task["exit_code"], code);
        assert_eq!(task["stdout"], "saved");
        assert_eq!(task["truncated"], true);
        assert!(task.get("error").is_none());
        assert!(
            job.exec_event(ExecEvent::Output {
                stderr: false,
                data: b"late"
            })
            .is_err()
        );
        assert_eq!(task, job.command("get_task", &Value::Null)?);
        let audit = owner.vault.recent_activity()?.remove(0);
        assert_eq!(audit.exit_code, Some(code));
        assert_eq!(audit.outcome, outcome);
    }
    Ok(())
}

#[test]
fn binary_filter_failure_keeps_its_reason_without_leaking_arbitrary_errors() -> Result<()> {
    let (owner, _) = fixture()?;
    let grant = owner.grants()?.remove(0);
    for (cause, expected) in [
        ("binary_file", "binary_file"),
        ("private path", "operation_failed"),
    ] {
        let job = Job::new(1, grant.clone(), "exec", None, Default::default());
        job.exec_event(ExecEvent::Dispatching)?;
        job.finish(&owner, Err(anyhow::anyhow!(cause)));
        let task = job.command("get_task", &Value::Null)?;
        assert_eq!(task["status"], "failed");
        assert_eq!(task["error"], expected);
        assert!(task.get("exit_code").is_none());
    }
    Ok(())
}

#[test]
fn open_timeout_and_explicit_rejection_do_not_imply_execution() -> Result<()> {
    let (owner, _) = fixture()?;
    let grant = owner.grants()?.remove(0);
    let pending = Job::new(1, grant.clone(), "exec", None, Default::default());
    pending.finish(&owner, Err(anyhow::anyhow!("timed_out")));
    assert!(pending.exec_event(ExecEvent::Dispatching).is_err());
    assert_eq!(pending.summary()["outcome"], "not_executed");
    let rejected = Job::new(2, grant, "exec", None, Default::default());
    rejected.exec_event(ExecEvent::Dispatching)?;
    rejected.exec_event(ExecEvent::Rejected)?;
    rejected.finish(&owner, Err(anyhow::anyhow!("exec_failed")));
    assert_eq!(rejected.summary()["outcome"], "not_executed");
    Ok(())
}
