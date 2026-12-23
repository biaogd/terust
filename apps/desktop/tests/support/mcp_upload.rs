use super::*;

pub(super) async fn review_writes(
    agent: &mut TestClient,
    monitor: &Monitor,
    host: i64,
    root: &Path,
) -> Result<()> {
    let path = root.join("change.txt");
    std::fs::write(&path, "original")?;
    let args = json!({"host_id":host,"path":path,"text":"changed","overwrite":true});
    let mut previous = 0;
    for allow in [false, true] {
        let decision = async {
            loop {
                for (peer, report) in monitor.reports() {
                    for job in report.jobs {
                        if job.operation == "write_file"
                            && job.id > previous
                            && let Some(request) = job.approval
                        {
                            assert!(request.contains("change.txt"));
                            assert!(request.contains("7 bytes"));
                            assert_eq!(
                                job.approval_detail.unwrap().reason,
                                ipc::ApprovalReason::FileChange
                            );
                            assert!(request.contains("Allow overwrite  true"));
                            assert_eq!(std::fs::read_to_string(&path)?, "original");
                            monitor.send(
                                peer,
                                if allow {
                                    Action::Allow(job.id)
                                } else {
                                    Action::Deny(job.id)
                                },
                            );
                            return Ok::<_, anyhow::Error>(job.id);
                        }
                    }
                }
                sleep(Duration::from_millis(25)).await;
            }
        };
        let (answer, task) = timeout(Duration::from_secs(8), async {
            tokio::try_join!(agent.tool("write_file", args.clone()), decision)
        })
        .await??;
        previous = task;
        assert_eq!(answer["task_id"], task);
        if allow {
            assert_eq!(answer["written"], 7, "{answer}");
        } else {
            assert_eq!(answer["error"], "approval_denied");
        }
        let read = agent
            .tool("read_file", json!({"host_id":host,"path":path}))
            .await?;
        assert_eq!(read["text"], if allow { "changed" } else { "original" });
    }
    std::fs::remove_file(path)?;
    Ok(())
}

async fn review(monitor: &Monitor, after: u64, allow: bool) -> Result<u64> {
    timeout(Duration::from_secs(8), async {
        loop {
            for (peer, report) in monitor.reports() {
                for job in report.jobs {
                    if job.operation != "upload_file" || job.id <= after {
                        continue;
                    }
                    if let Some(request) = job.approval {
                        assert!(request.contains("Local file") && request.contains("large.bin"));
                        assert!(
                            request.contains("Remote file") && request.contains("received.bin")
                        );
                        assert!(request.contains("Allow overwrite  Yes"));
                        assert_eq!(
                            job.approval_detail.unwrap().reason,
                            ipc::ApprovalReason::LocalUpload
                        );
                        assert!(job.command.is_none() && job.preview.is_empty());
                        monitor.send(
                            peer,
                            if allow {
                                Action::Allow(job.id)
                            } else {
                                Action::Deny(job.id)
                            },
                        );
                        return job.id;
                    }
                }
            }
            sleep(Duration::from_millis(30)).await;
        }
    })
    .await
    .context("missing upload approval")
}

pub(super) async fn local_upload(
    agent: &mut TestClient,
    monitor: &Monitor,
    vault: &Vault,
    id: i64,
    root: &Path,
    token: &str,
) -> Result<()> {
    let source = root.parent().unwrap().join("large.bin");
    let target = root.join("received.bin");
    let mut args = json!({"host_id":id,"path":target,"local_path":source,"overwrite":true});
    std::fs::write(&target, b"original")?;
    // Even Full Access needs approval. A denied request must not probe the missing source.
    let (denied, reviewed) = tokio::join!(
        agent.tool("upload_file", args.clone()),
        review(monitor, 0, false)
    );
    let denied_id = reviewed?;
    assert_eq!(denied?["error"], "approval_denied");
    assert_eq!(std::fs::read(&target)?, b"original");

    // A missing local file followed by a successful upload to the same
    // destination should be identifiable as a retry in encrypted activity.
    args["task_group_id"] = json!("deploy");
    let (missing, reviewed) = tokio::join!(
        agent.tool("upload_file", args.clone()),
        review(monitor, denied_id, true)
    );
    let missing_id = reviewed?;
    assert_eq!(missing?["error"], "local_file_unavailable");
    assert_eq!(std::fs::read(&target)?, b"original");

    let bytes: Vec<u8> = (0..2 * 1024 * 1024 + 17).map(|i| i as u8).collect();
    std::fs::write(&source, &bytes)?;
    let (result, reviewed) = tokio::join!(
        agent.tool("upload_file", args.clone()),
        review(monitor, missing_id, true)
    );
    let approved_id = reviewed?;
    let result = result?;
    assert_eq!(result["task_id"], approved_id);
    assert_eq!(result["written"], bytes.len(), "{result}");
    assert_eq!(result["finished"], true);
    assert_eq!(std::fs::read(&target)?, bytes);
    assert!(!result.to_string().contains("large.bin"));

    // The same upload is larger than the HTTP request limit. Only the path crosses MCP.
    vault.enable_mcp_http(true)?;
    let listener = terust_mcp::http::Listener::start(
        vault.clone(),
        monitor.local_control(),
        0,
        &tokio::runtime::Handle::current(),
    )?;
    let mut http = http::Http::new(listener.port(), token)?;
    http.init().await?;
    let mut background = args;
    background["background"] = json!(true);
    std::fs::remove_file(&target)?;
    let started = http.tool("upload_file", background).await?;
    let task = review(monitor, approved_id, true).await?;
    assert_eq!(started["task_id"], task);
    let result = timeout(Duration::from_secs(10), async {
        loop {
            let result = http.tool("get_task", json!({"task_id":task})).await?;
            if result["finished"] == true {
                return Ok::<_, anyhow::Error>(result);
            }
            sleep(Duration::from_millis(30)).await;
        }
    })
    .await??;
    assert_eq!(result["written"], bytes.len(), "{result}");
    assert_eq!(std::fs::read(&target)?, bytes);
    let audits: Vec<_> = vault
        .recent_activity()?
        .into_iter()
        .filter(|row| row.operation == "upload_file")
        .collect();
    assert_eq!(audits.len(), 4);
    let retry_key = |i: usize| audits[i].task.as_ref().unwrap().retry_key;
    assert!(retry_key(1).is_some());
    assert_eq!(retry_key(1), retry_key(2));
    assert_ne!(retry_key(0), retry_key(1));
    assert_eq!(audits[2].outcome, "local_file_unavailable");
    for (row, job) in audits
        .iter()
        .zip([task, approved_id, missing_id, denied_id])
    {
        assert_eq!(row.task.as_ref().unwrap().job, job);
        assert!(row.log.is_none() && row.command.is_none());
    }
    listener.shutdown().await;
    vault.enable_mcp_http(false)?;
    std::fs::remove_file(target)?;
    Ok(())
}
