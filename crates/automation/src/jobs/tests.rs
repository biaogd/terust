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
