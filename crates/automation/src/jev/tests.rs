use super::*;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
};

fn reply(choice: &str, confidence: Value) -> String {
    json!({
        "model":"jev-1.14.0",
        "answers":{"decision":{"type":"choice", "choice":choice, "confidence":confidence,
            "probabilities":{"read_only":0.999,"review":0.001}}}
    })
    .to_string()
}

#[test]
fn only_strictly_above_ninety_percent_with_read_only_choice() {
    for score in [0.9001, 0.94, 1.0] {
        assert!(accepted(reply("read_only", json!(score)).as_bytes()).is_ok());
    }
    for value in [
        json!(0.90),
        json!(0.89),
        json!(1.1),
        json!(-1),
        json!("0.98"),
        Value::Null,
    ] {
        assert!(accepted(reply("read_only", value).as_bytes()).is_err());
    }
    for choice in ["review", "unknown", "READ_ONLY", "read_only "] {
        assert!(accepted(reply(choice, json!(0.99)).as_bytes()).is_err());
    }
    let valid = reply("read_only", json!(0.99));
    for body in [
        valid.replace("confidence", "probability"),
        valid.replace("jev-", "other-"),
        valid.replace(r#""type":"choice""#, r#""type":"boolean""#),
        "{}".into(),
        "not json".into(),
    ] {
        assert!(accepted(body.as_bytes()).is_err());
    }
}

async fn mock(status: u16, body: String) -> (String, tokio::task::JoinHandle<Value>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}/v1/systemone", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        let (socket, _) = listener.accept().await.unwrap();
        let mut socket = BufReader::new(socket);
        let mut header = String::new();
        while !header.ends_with("\r\n\r\n") {
            assert!(socket.read_line(&mut header).await.unwrap() > 0);
        }
        let header = header.to_ascii_lowercase();
        assert!(header.starts_with("post /v1/systemone "));
        assert!(header.contains("authorization: bearer test-token\r\n"));
        let size = header
            .lines()
            .find_map(|line| line.strip_prefix("content-length: "))
            .unwrap();
        let mut payload = vec![0; size.parse().unwrap()];
        socket.read_exact(&mut payload).await.unwrap();
        let response = format!(
            "HTTP/1.1 {status} Test\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        socket
            .get_mut()
            .write_all(response.as_bytes())
            .await
            .unwrap();
        serde_json::from_slice(&payload).unwrap()
    });
    (endpoint, task)
}

fn fixture(endpoint: String) -> Result<(Arc<Session>, Grant)> {
    let (mut owner, _) = jobs::tests::fixture()?;
    Arc::get_mut(&mut owner).unwrap().jev.endpoint = Some(endpoint);
    let settings = owner.vault.seal_jev_key("test-token", true)?;
    owner
        .vault
        .save_desktop_preferences(&json!({"mcp_jev": settings}).to_string())?;
    owner.vault.grant_mcp(
        owner.client.id,
        &owner.vault.mcp_targets()?,
        &Policy {
            access: Access::AskBeforeChanges,
            ..Default::default()
        },
    )?;
    let grant = owner.grants()?.remove(0);
    Ok((owner, grant))
}

async fn check(owner: &Session, grant: &Grant, command: &str) -> Option<readonly::Plan> {
    let refusal = readonly::plan(command, &grant.policy).unwrap_err();
    owner
        .jev
        .review(owner, grant, command, &refusal.into_risks())
        .await
        .ok()?
        .map(|(plan, _)| plan)
}

#[tokio::test]
async fn mixed_query_sends_one_redacted_request_and_keeps_the_batch() -> Result<()> {
    let (url, request) = mock(200, reply("read_only", json!(0.96))).await;
    let (owner, grant) = file_fixture(url)?;
    let query = "uptime; vmstat 1 3; grep -ic customer /srv/private/app.log; lsof -i :8443";
    for extra in [
        "sudo id",
        "rm file",
        "cat ../secret",
        "docker ps",
        "unknown",
    ] {
        assert!(
            check(&owner, &grant, &format!("{query}; {extra}"))
                .await
                .is_none()
        );
    }
    assert!(matches!(
        check(&owner, &grant, query).await,
        Some(readonly::Plan::Batch(_))
    ));
    let body = request.await?;
    assert_eq!(
        body["state"],
        json!({
            "command": "vmstat 1 3\ngrep -Fic PATTERN FILE\nlsof -nP -i:PORT"
        })
    );
    for secret in ["/srv", "private", "customer", "app.log", "8443", "uptime"] {
        assert!(!body.to_string().contains(secret));
    }
    assert!(matches!(
        check(&owner, &grant, query).await,
        Some(readonly::Plan::Batch(_))
    ));
    assert!(owner.slots.lock().unwrap().is_empty());
    Ok(())
}

fn file_fixture(url: String) -> Result<(Arc<Session>, Grant)> {
    let (owner, mut grant) = fixture(url)?;
    grant.policy.files = Files::Read;
    grant.policy.root = "/srv/private".into();
    owner
        .vault
        .grant_mcp(owner.client.id, &owner.vault.mcp_targets()?, &grant.policy)?;
    let grant = owner.grants()?.remove(0);
    Ok((owner, grant))
}

#[tokio::test]
async fn sanitized_request_and_positive_cache_are_scoped_to_exact_command_and_settings()
-> Result<()> {
    let (url, request) = mock(200, reply("read_only", json!(0.95))).await;
    let (owner, grant) = fixture(url)?;
    let cmd = "echo 'private'; ps -C confidential -o pid,comm | head --lines 3";
    let Some(readonly::Plan::Shell(script)) = check(&owner, &grant, cmd).await else {
        panic!()
    };
    assert!(script.contains("/usr/bin/env -i") && script.contains("ps '-C' 'confidential'"));
    let body = request.await?;
    assert_eq!(body["model"], "jev-latest");
    assert_eq!(body["questions"]["decision"]["type"], "choice");
    assert_eq!(
        body["state"],
        json!({"command":"ps -C PROCESS -o pid,comm | head --lines 3"})
    );
    for secret in ["private", "confidential", "fixture.invalid", "test-token"] {
        assert!(!body.to_string().contains(secret));
    }
    // The single-use server is gone. Only the original request can hit.
    assert!(check(&owner, &grant, cmd).await.is_some());
    assert!(
        check(&owner, &grant, &cmd.replace("3", "4"))
            .await
            .is_none()
    );
    let settings = owner.vault.desktop_preferences()?.unwrap();
    owner.vault.save_desktop_preferences("{}")?;
    assert!(check(&owner, &grant, cmd).await.is_none());
    owner.vault.save_desktop_preferences(&settings)?;
    owner.jev.entries.lock().await[0].1 -= TTL;
    assert!(check(&owner, &grant, cmd).await.is_none());
    Ok(())
}

#[tokio::test]
async fn changes_to_credentials_or_grants_invalidate_prior_auto_approval() -> Result<()> {
    for rotate_key in [false, true] {
        let (url, request) = mock(200, reply("read_only", json!(0.97))).await;
        let (owner, grant) = fixture(url)?;
        let command = "getconf LONG_BIT";
        assert!(check(&owner, &grant, command).await.is_some());
        request.await?;
        if rotate_key {
            let new_key = owner.vault.seal_jev_key("rotated", true)?;
            owner
                .vault
                .save_desktop_preferences(&json!({"mcp_jev": new_key}).to_string())?;
        } else {
            let mut policy = grant.policy.clone();
            policy.queries.docker = true;
            owner
                .vault
                .grant_mcp(owner.client.id, &owner.vault.mcp_targets()?, &policy)?;
        }
        let current = owner.grants()?.remove(0);
        assert!(check(&owner, &current, command).await.is_none());
    }
    Ok(())
}

#[tokio::test]
async fn disabling_while_jev_is_in_flight_discards_a_positive_answer() -> Result<()> {
    let server = TcpListener::bind("127.0.0.1:0").await?;
    let (owner, grant) = fixture(format!("http://{}", server.local_addr()?))?;
    let disable = async {
        let (mut socket, _) = server.accept().await.unwrap();
        let mut buf = [0; 2048];
        assert!(socket.read(&mut buf).await.unwrap() > 0);
        owner.vault.save_desktop_preferences("{}").unwrap();
        let body = reply("read_only", json!(0.99));
        socket
            .write_all(
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                )
                .as_bytes(),
            )
            .await
            .unwrap();
    };
    let (plan, ()) = tokio::join!(check(&owner, &grant, "getconf LONG_BIT"), disable);
    assert!(plan.is_none());
    assert!(owner.jev.entries.lock().await.is_empty());
    Ok(())
}

#[tokio::test]
async fn uncertain_results_retain_one_original_prompt_and_no_ssh_dispatch() -> Result<()> {
    for (status, body, issue) in [
        (
            200,
            reply("read_only", json!(0.90)),
            JevIssue::LowConfidence,
        ),
        (200, reply("review", json!(0.99)), JevIssue::Review),
        (200, "{".into(), Unavailable),
        (
            200,
            format!("{}{}", reply("read_only", json!(1)), " ".repeat(MAX_BODY)),
            Unavailable,
        ),
        (302, reply("read_only", json!(1)), Unavailable),
        (401, reply("read_only", json!(1)), JevIssue::KeyRejected),
        (403, reply("read_only", json!(1)), JevIssue::KeyRejected),
        (429, reply("read_only", json!(1)), Unavailable),
        (503, reply("read_only", json!(1)), Unavailable),
    ] {
        for (command, risks) in [
            ("uname; getconf LONG_BIT && id", 1),
            ("uptime; grep -c ERR app.log && nginx -v 2>&1", 2),
        ] {
            let (url, request) = mock(status, body.clone()).await;
            let (owner, grant) = file_fixture(url)?;
            let task = owner
                .call(
                    "exec",
                    json!({"host_id":grant.host.id.0, "command":command,"background":true}),
                    CancellationToken::new(),
                )
                .await?;
            let id = task["task_id"].as_u64().unwrap();
            let job = owner.jobs.lock().unwrap()[&id].clone();
            tokio::time::timeout(Duration::from_secs(3), async {
                while job.activity(None).approval.is_none() {
                    tokio::task::yield_now().await;
                }
            })
            .await?;
            tokio::time::timeout(Duration::from_secs(3), request).await??;
            let activity = job.activity(None);
            assert!(activity.approval.unwrap().ends_with(command));
            let detail = activity.approval_detail.unwrap();
            assert_eq!(detail.risks.len(), risks);
            assert_eq!(detail.jev, Some(issue));
            assert!(owner.jev.entries.lock().await.is_empty());
            assert!(owner.slots.lock().unwrap().is_empty());
            owner.control(Action::Deny(id));
        }
    }
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn timeout_falls_back_without_retry() -> Result<()> {
    let server = TcpListener::bind("127.0.0.1:0").await?;
    let (owner, grant) = fixture(format!("http://{}", server.local_addr()?))?;
    let start = tokio::time::Instant::now();
    let cmd = "getconf LONG_BIT";
    let risks = readonly::plan(cmd, &grant.policy).unwrap_err().into_risks();
    assert_eq!(
        owner
            .jev
            .review(&owner, &grant, cmd, &risks)
            .await
            .unwrap_err(),
        JevIssue::Timeout
    );
    assert_eq!(start.elapsed(), TIMEOUT);
    Ok(())
}
