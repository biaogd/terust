use super::*;
use crate::ipc::{ApprovalDetail, ApprovalReason, RiskSpan};
use terust_session::{Command, ExitReason};
use terust_ssh::ExecEvent;
use terust_vault::{LogInfo, mcp::Record};
use tokio::sync::oneshot;

const CAP: usize = 256 * 1024;
pub(super) enum Operation {
    Query(String),
    Inspect(files::Batch),
    Command(String, Vec<RiskSpan>),
    Snippet(i64, String),
    ReadFile,
    WriteFile(Option<files::LocalUpload>),
    Shell,
}
impl Operation {
    // Compare only within a task. Never put commands, local paths or file
    // contents into the task metadata, even when session logging is off.
    fn retry_key(&self, session: SessionId, group: &[u8; 32], args: &Value) -> Option<[u8; 32]> {
        use ring::hmac;
        let key = hmac::Key::new(hmac::HMAC_SHA256, &session.0);
        let mut tag = hmac::Context::with_key(&key);
        tag.update(group);
        match self {
            Self::Command(cmd, _) | Self::Query(cmd) => tag.update(cmd.as_bytes()),
            Self::Inspect(_) => tag.update(args["command"].as_str()?.as_bytes()),
            Self::Snippet(id, script) => {
                tag.update(&id.to_le_bytes());
                tag.update(script.as_bytes());
            }
            Self::ReadFile | Self::WriteFile(_) => {
                tag.update(args["path"].as_str()?.as_bytes());
                if let Some(dest) = args["destination"].as_str() {
                    tag.update(&[0]);
                    tag.update(dest.as_bytes());
                }
            }
            Self::Shell => return None,
        }
        Some(tag.sign().as_ref().try_into().unwrap())
    }

    pub fn parse(owner: &Session, g: &Grant, op: &str, args: &Value) -> Result<Self> {
        let p = &g.policy;
        match op {
            "exec" => {
                ensure!(
                    !matches!(p.access, Access::Disabled | Access::SnippetsOnly),
                    "execution_not_authorized"
                );
                let command = string(args, "command")?;
                ensure!(
                    !command.trim().is_empty() && command.len() <= 8192 && !command.contains('\0'),
                    "invalid_command"
                );
                if matches!(p.access, Access::ReadOnly | Access::AskBeforeChanges) {
                    return match readonly::plan(command, p) {
                        Ok(readonly::Plan::Shell(script)) => Ok(Self::Query(script)),
                        Ok(readonly::Plan::Batch(batch)) => Ok(Self::Inspect(batch)),
                        Err(_) if p.access == Access::ReadOnly => bail!("read_only"),
                        Err(refusal) => Ok(Self::Command(command.into(), refusal.into_risks())),
                    };
                }
                Ok(Self::Command(command.into(), Vec::new()))
            }
            "run_snippet" => {
                let id = number(args, "snippet_id")?;
                let snippet = owner
                    .vault
                    .snippets()?
                    .into_iter()
                    .find(|s| s.id == id && p.allows(s))
                    .context("snippet_not_authorized")?;
                Ok(Self::Snippet(id, snippet.script))
            }
            "open_session" => {
                ensure!(p.access == Access::Full, "full_access_required");
                Ok(Self::Shell)
            }
            "list_directory" | "read_file" | "file_stat" | "download_file" => {
                ensure!(p.files != Files::Disabled, "files_not_authorized");
                Ok(Self::ReadFile)
            }
            "write_file" | "upload_file" | "rename_file" => {
                ensure!(p.can_write_files(), "files_not_authorized");
                files::validate_destination(args, op, &p.root)?;
                let local = if op == "upload_file" {
                    files::LocalUpload::parse(args)?
                } else {
                    None
                };
                Ok(Self::WriteFile(local))
            }
            _ => bail!("unknown_tool"),
        }
    }
}

#[derive(Default)]
struct Output {
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    truncated: bool,
    total: usize,
}
impl Output {
    fn append(&mut self, stderr: bool, data: &[u8], tail: bool) {
        let dest = if stderr {
            &mut self.stderr
        } else {
            &mut self.stdout
        };
        self.total += data.len();
        if tail {
            dest.extend_from_slice(data);
            if dest.len() > CAP {
                dest.drain(..dest.len() - CAP);
                self.truncated = true;
            }
        } else {
            let n = data.len().min(CAP - dest.len());
            dest.extend_from_slice(&data[..n]);
            self.truncated |= n < data.len();
        }
    }
    fn text(&self) -> String {
        let mut transcript = terust_terminal::Transcript::default();
        transcript.feed(&self.stdout);
        if !self.stderr.is_empty() {
            transcript.feed(b"\r\n");
            transcript.feed(&self.stderr);
        }
        transcript.snapshot()
    }
}

struct Approval {
    request: String,
    detail: ApprovalDetail,
    reply: oneshot::Sender<bool>,
    deadline: tokio::time::Instant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dispatch {
    Pending,
    Sent,
    Rejected,
    Exited(u32),
}

struct State {
    status: &'static str,
    dispatch: Dispatch,
    logged_command: Option<zeroize::Zeroizing<String>>,
    approval: Option<Approval>,
    input: Option<terust_session::CommandSender>,
    output: Output,
    result: Option<Value>,
    elapsed: Option<i64>,
}

fn command_outcome(exit_code: Option<u32>, dispatch: Dispatch) -> &'static str {
    match exit_code {
        Some(0) => "success",
        Some(_) => "nonzero_exit",
        None if dispatch == Dispatch::Sent => "unknown",
        None => "not_executed",
    }
}

pub(super) struct Job {
    id: u64,
    task: terust_vault::mcp::TaskContext,
    pub grant: Grant,
    op: String,
    start: Instant,
    stop: CancellationToken,
    state: Mutex<State>,
    epoch: Option<i64>,
}

impl Job {
    fn new(id: u64, grant: Grant, op: &str, epoch: Option<i64>, hint: tasks::Resolved) -> Self {
        Self {
            id,
            task: hint.context(id),
            grant,
            op: op.into(),
            start: Instant::now(),
            stop: CancellationToken::new(),
            epoch,
            state: Mutex::new(State {
                status: "starting",
                dispatch: Dispatch::Pending,
                logged_command: None,
                approval: None,
                input: None,
                output: Output::default(),
                result: None,
                elapsed: None,
            }),
        }
    }
    fn duration(&self, s: &State) -> i64 {
        s.elapsed
            .unwrap_or_else(|| self.start.elapsed().as_millis() as i64)
    }
    pub fn finished(&self) -> bool {
        self.state.lock().unwrap().result.is_some()
    }
    pub fn summary(&self) -> Value {
        self.summary_for(&self.state.lock().unwrap())
    }
    fn summary_for(&self, s: &State) -> Value {
        let mut summary = json!({
            "task_id":self.id, "host_id":self.grant.host.id.0, "operation":self.op,
            "status":s.status, "duration_ms":self.duration(s), "finished":s.result.is_some(),
            "cancel_requested":self.stop.is_cancelled(),
        });
        if let Some(result) = &s.result {
            // Keep output, file data and session input out of list_tasks.
            for key in [
                "outcome",
                "exit_code",
                "error",
                "retry_safe",
                "audit_warning",
            ] {
                if let Some(value) = result.get(key) {
                    summary[key] = value.clone();
                }
            }
        }
        summary
    }
    pub fn activity(&self, epoch: Option<i64>) -> Activity {
        let s = self.state.lock().unwrap();
        let preview = if epoch.is_some() && self.epoch == epoch {
            let b = &s.output.stdout;
            let mut t = terust_terminal::Transcript::default();
            t.feed(&b[b.len().saturating_sub(2048)..]);
            t.snapshot()
        } else {
            String::new()
        };
        Activity {
            id: self.id,
            task: Some(self.task.clone()),
            command: s
                .logged_command
                .as_deref()
                .filter(|_| epoch.is_some() && epoch == self.epoch)
                .map(|c| c.chars().take(200).collect()),
            host: self.grant.host.id.0,
            label: label(&self.grant),
            operation: self.op.clone(),
            status: s.status.into(),
            duration: self.duration(&s),
            preview,
            approval: s.approval.as_ref().map(|a| a.request.clone()),
            approval_detail: s.approval.as_ref().map(|a| a.detail.clone()),
            approval_remaining_ms: s.approval.as_ref().map(|a| {
                a.deadline
                    .saturating_duration_since(tokio::time::Instant::now())
                    .as_millis() as u64
            }),
        }
    }
    pub fn decide(&self, allow: bool) {
        if let Some(a) = self.state.lock().unwrap().approval.take()
            && !self.stop.is_cancelled()
            && tokio::time::Instant::now() < a.deadline
        {
            let _ = a.reply.send(allow);
        }
    }
    fn request_cancel(&self, s: &mut State) -> &'static str {
        if s.result.is_some() {
            "already_finished"
        } else if s.elapsed.is_some() {
            "finishing"
        } else if self.stop.is_cancelled() {
            "already_requested"
        } else {
            self.stop.cancel();
            s.input = None;
            s.approval = None;
            "requested"
        }
    }
    pub(super) fn cancel(&self) {
        self.request_cancel(&mut self.state.lock().unwrap());
    }

    fn exec_event(&self, event: ExecEvent<'_>) -> Result<()> {
        let mut s = self.state.lock().unwrap();
        // SSH cleanup runs on a separate task. Seal the output and dispatch
        // evidence together, before writing the audit row.
        ensure!(s.elapsed.is_none(), "cancelled");
        match event {
            ExecEvent::Dispatching => {
                ensure!(!self.stop.is_cancelled(), "cancelled");
                s.dispatch = Dispatch::Sent;
            }
            ExecEvent::Rejected => s.dispatch = Dispatch::Rejected,
            ExecEvent::ExitStatus(code) => s.dispatch = Dispatch::Exited(code),
            ExecEvent::Output { stderr, data } => s.output.append(stderr, data, false),
        }
        Ok(())
    }
    pub fn command(&self, op: &str, args: &Value) -> Result<Value> {
        if op != "get_task" && op != "cancel_task" {
            ensure!(self.op == "open_session", "not_a_session");
        }
        let mut s = self.state.lock().unwrap();
        if matches!(op, "cancel_task" | "close_session") {
            let cancellation = self.request_cancel(&mut s);
            return Ok(json!({
                "cancelled": cancellation == "requested",
                "cancellation": cancellation,
                "task": self.summary_for(&s),
            }));
        }
        let mut v = self.summary_for(&s);
        if op == "session_write" {
            ensure!(!self.stop.is_cancelled(), "session_not_ready");
            let input = string(args, "input")?;
            ensure!(input.len() <= 32768, "input_too_large");
            s.input
                .as_ref()
                .context("session_not_ready")?
                .try_send(Command::Write(input.as_bytes().to_vec()))
                .map_err(|_| anyhow::anyhow!("session_busy"))?;
            return Ok(json!({"queued":true}));
        }
        if let Some(result) = s.result.as_ref().and_then(Value::as_object) {
            v.as_object_mut().unwrap().extend(result.clone());
        }
        let out = &s.output;
        let start = out.total.saturating_sub(out.stdout.len());
        let offset = if op == "session_read" {
            args["cursor"].as_u64().unwrap_or(0) as usize
        } else {
            0
        };
        let index = if op == "session_read" {
            offset.saturating_sub(start).min(out.stdout.len())
        } else {
            0
        };
        v["stdout"] = json!(String::from_utf8_lossy(&out.stdout[index..]));
        v["stderr"] = json!(String::from_utf8_lossy(&out.stderr));
        // A directory can be truncated even when the process streams are empty.
        v["truncated"] = json!(out.truncated || v["truncated"] == true);
        if self.op == "open_session" {
            v["cursor"] = json!(out.total);
        }
        Ok(v)
    }
    async fn approve(
        &self,
        owner: &Session,
        command: String,
        mut detail: ApprovalDetail,
    ) -> Result<()> {
        for _ in 0..10 {
            if owner.online.load(Ordering::Acquire) {
                break;
            }
            sleep(Duration::from_millis(100)).await;
        }
        ensure!(owner.online.load(Ordering::Acquire), "approval_required");
        let target = &self.grant.host.profile.target;
        let mut request = format!("{}@{}\n\n", target.username, target.endpoint);
        if detail.reason == ApprovalReason::SharedSnippet {
            request.push_str("Run shared snippet\n\n");
        }
        for risk in &mut detail.risks {
            risk.range.start += request.len();
            risk.range.end += request.len();
        }
        request.push_str(&command);
        let (tx, rx) = oneshot::channel();
        let deadline = tokio::time::Instant::now() + Duration::from_secs(90);
        {
            let mut s = self.state.lock().unwrap();
            ensure!(!self.stop.is_cancelled(), "cancelled");
            s.status = "awaiting_approval";
            s.approval = Some(Approval {
                request,
                detail,
                reply: tx,
                deadline,
            });
        }
        let reply = tokio::time::timeout_at(deadline, rx).await;
        ensure!(!self.stop.is_cancelled(), "cancelled");
        let allowed = reply
            .context("approval_expired")?
            .context("approval_expired")?;
        ensure!(allowed, "approval_denied");
        Ok(())
    }
    async fn execute(
        self: &Arc<Self>,
        owner: &Arc<Session>,
        operation: Operation,
        args: &Value,
    ) -> Result<Value> {
        let policy = &self.grant.policy;
        let access = policy.access;
        let mut operation = operation;
        let mut reviewed = None;
        let mut jev = None;
        if let Operation::Command(command, risks) = &operation {
            match owner.jev.review(owner, &self.grant, command, risks).await {
                Ok(Some((plan, settings))) => {
                    owner.verify(&self.grant)?;
                    operation = match plan {
                        readonly::Plan::Shell(script) => Operation::Query(script),
                        readonly::Plan::Batch(batch) => Operation::Inspect(batch),
                    };
                    reviewed = Some(settings);
                }
                Ok(None) => {}
                Err(issue) => jev = Some(issue),
            }
        }
        // Under mandatory approval, analysis is advisory only. A successful
        // plan must never replace the original command or skip the prompt.
        let explain = |code: &str| {
            readonly::plan(code, policy)
                .err()
                .map(|e| e.into_risks())
                .unwrap_or_default()
        };
        let review = match &operation {
            Operation::Command(command, _) if access == Access::Ask => Some((
                command.clone(),
                ApprovalReason::EveryCommand,
                explain(command),
            )),
            Operation::Command(command, risks) if access != Access::Full => {
                Some((command.clone(), ApprovalReason::Command, risks.clone()))
            }
            Operation::Snippet(_, code)
                if !matches!(access, Access::Full | Access::SnippetsOnly) =>
            {
                Some((code.clone(), ApprovalReason::SharedSnippet, explain(code)))
            }
            // One combined decision for both the local read and remote write.
            Operation::WriteFile(Some(upload)) => {
                Some((upload.request(args)?, ApprovalReason::LocalUpload, vec![]))
            }
            Operation::WriteFile(None) if access != Access::Full => Some((
                files::review(&self.op, args)?,
                ApprovalReason::FileChange,
                vec![],
            )),
            _ => None,
        };
        if let Some((request, reason, risks)) = review {
            self.approve(owner, request, ApprovalDetail { reason, risks, jev })
                .await?;
            owner.verify(&self.grant)?;
        }
        self.state.lock().unwrap().status = "connecting";
        let work =
            async {
                let conn = owner.connect(&self.grant).await?;
                let verify = {
                    let owner = owner.clone();
                    let job = self.clone();
                    move || {
                        owner.verify(&job.grant)?;
                        if let Some(settings) = &reviewed {
                            ensure!(
                                owner.vault.jev_settings()?.as_ref() == Some(settings),
                                "access_revoked"
                            );
                        }
                        Ok(())
                    }
                };
                verify()?;
                self.state.lock().unwrap().status = "running";
                if let Operation::Snippet(id, code) = &operation {
                    ensure!(
                        owner.vault.snippets()?.iter().any(|s| s.id == *id
                            && s.script == *code
                            && self.grant.policy.allows(s)),
                        "snippet_changed"
                    );
                }
                match operation {
                    Operation::Inspect(batch) => {
                        if self.epoch.is_some() {
                            self.state.lock().unwrap().logged_command =
                                Some(zeroize::Zeroizing::new(string(args, "command")?.to_owned()));
                        }
                        let job = self.clone();
                        let code = batch
                            .run(conn, verify, move |event| job.exec_event(event))
                            .await?;
                        Ok(json!({"exit_code": code}))
                    }
                    Operation::Snippet(_, command)
                    | Operation::Query(command)
                    | Operation::Command(command, _) => {
                        if self.epoch.is_some() {
                            self.state.lock().unwrap().logged_command =
                                Some(zeroize::Zeroizing::new(command.clone()));
                        }
                        let job = self.clone();
                        let exit = conn
                            .exec_with_events(command, move |event| job.exec_event(event))
                            .await
                            .with_context(|| match self.state.lock().unwrap().dispatch {
                                Dispatch::Pending if self.stop.is_cancelled() => "cancelled",
                                Dispatch::Sent => "disconnected",
                                _ => "exec_failed",
                            })?;
                        Ok(json!({"exit_code":exit}))
                    }
                    Operation::ReadFile => {
                        files::run(conn, &self.grant.policy, &self.op, args, None).await
                    }
                    Operation::WriteFile(local) => {
                        files::run(conn, &self.grant.policy, &self.op, args, local).await
                    }
                    Operation::Shell => {
                        let session = conn.open_shell();
                        self.state.lock().unwrap().status = "opening";
                        loop {
                            match session.events().recv().await.context("disconnected")? {
                                Event::Data(data) => {
                                    self.state.lock().unwrap().output.append(false, &data, true)
                                }
                                Event::Connected => {
                                    let mut s = self.state.lock().unwrap();
                                    s.status = "running";
                                    s.input = Some(session.input());
                                }
                                Event::Finished(ExitReason::Exited(code)) => {
                                    return Ok(json!({"exit_code":code}));
                                }
                                _ => bail!("disconnected"),
                            }
                        }
                    }
                }
            };
        let seconds = args["timeout"].as_u64().unwrap_or(
            if self.op == "open_session"
                || self.op == "upload_file" && args.get("local_path").is_some()
            {
                3600
            } else {
                30
            },
        );
        ensure!((1..=86400).contains(&seconds), "invalid_timeout");
        tokio::time::timeout(Duration::from_secs(seconds), work)
            .await
            .context("timed_out")?
    }
    fn finish(&self, owner: &Session, result: Result<Value>) {
        let (dispatch, duration) = {
            let mut s = self.state.lock().unwrap();
            let duration = self.duration(&s);
            s.elapsed = Some(duration);
            s.approval = None;
            s.input = None;
            (s.dispatch, duration)
        };
        if let Some(slot) = owner.slots.lock().unwrap().get(&self.grant.host.id.0)
            && slot.grant == self.grant
        {
            *slot.last.lock().unwrap() = Instant::now();
        }
        let (status, mut value) = match result {
            Ok(value) => ("completed", value),
            // An exit status can precede EOF. A timeout or cancellation while
            // draining output must not erase the server's confirmed result.
            Err(_) if let Dispatch::Exited(code) = dispatch => {
                ("completed", json!({"exit_code":code, "truncated":true}))
            }
            Err(e) => {
                let code = e.to_string();
                let reason = match code.as_str() {
                    "timed_out"
                    | "cancelled"
                    | "approval_required"
                    | "approval_denied"
                    | "approval_expired"
                    | "access_revoked"
                    | "client_revoked"
                    | "authentication_required"
                    | "host_key_changed"
                    | "connection_failed"
                    | "exec_failed"
                    | "disconnected"
                    | "invalid_timeout"
                    | "snippet_changed"
                    | "file_too_large"
                    | "binary_file"
                    | "directory_too_large"
                    | "local_file_unavailable"
                    | "source_changed"
                    | "symlink_denied"
                    | "outside_directory"
                    | "invalid_root"
                    | "path_unavailable"
                    | "overwrite_required"
                    | "invalid_destination"
                    | "not_utf8"
                    | "invalid_base64"
                    | "invalid_arguments"
                    | "not_regular_file"
                    | "sftp_unavailable" => code.as_str(),
                    _ => "operation_failed",
                };
                ("failed", json!({"error":reason}))
            }
        };
        let exit_code = value["exit_code"].as_u64().map(|code| code as u32);
        let (body, truncated) = {
            let mut s = self.state.lock().unwrap();
            let text = if let Some(command) = s.logged_command.take() {
                let mut transcript = terust_terminal::Transcript::default();
                transcript.feed(command.as_bytes());
                Some(format!("$ {}\n{}", transcript.snapshot(), s.output.text()))
            } else if self.epoch.is_some() && s.output.total > 0 {
                Some(s.output.text())
            } else {
                None
            };
            (text, s.output.truncated || value["truncated"] == true)
        };
        let output = self.epoch.zip(body.as_deref()).map(|(epoch, text)| {
            let target = &self.grant.host.profile.target;
            let mut detail = format!("{}@{} · {}", target.username, target.endpoint, self.op);
            if let Some(exit) = exit_code {
                detail.push_str(&format!(" · Exit code {exit}"));
            }
            if truncated {
                detail.push_str(" · Output truncated");
            }
            (
                epoch,
                LogInfo {
                    scope: format!("mcp:{}", self.grant.id),
                    account: owner.client.label.clone(),
                    device: "MCP".into(),
                    host: label(&self.grant),
                    detail,
                    ..Default::default()
                },
                text,
            )
        });
        let (outcome, error) = if matches!(self.op.as_str(), "exec" | "run_snippet") {
            let outcome = command_outcome(exit_code, dispatch);
            value["outcome"] = json!(outcome);
            if outcome == "unknown" {
                value["retry_safe"] = json!(false);
                value["message"] =
                    json!("The command may have executed. Verify remote state before retrying.");
            }
            (outcome, value["error"].as_str())
        } else {
            // Interactive shells and file transfers keep their existing audit events.
            let event = match exit_code {
                Some(1..) => "nonzero_exit",
                _ => value["error"].as_str().unwrap_or(status),
            };
            (event, None)
        };
        if owner
            .vault
            .mcp_record_task(
                Record {
                    host_label: &label(&self.grant),
                    client: owner.client.id,
                    host: self.grant.host.id.0,
                    grant_id: self.grant.id,
                    operation: &self.op,
                    outcome,
                    error,
                    exit_code,
                    duration,
                    output,
                },
                Some(&self.task),
            )
            .is_err()
        {
            value["audit_warning"] = json!(true);
        }
        let mut s = self.state.lock().unwrap();
        s.status = status;
        s.result = Some(value);
        owner.revision.fetch_add(1, Ordering::Relaxed);
        owner.changed.notify_one();
    }
}

impl Session {
    fn next_task_id(&self) -> Result<u64> {
        let mut ids = self.ids.lock().unwrap();
        if ids.is_empty() {
            *ids = self.vault.reserve_mcp_task_ids()?;
        }
        ids.next().context("task_unavailable")
    }

    pub(super) async fn submit(
        self: &Arc<Self>,
        grant: Grant,
        operation: Operation,
        op: &str,
        args: Value,
        cancel: CancellationToken,
        hint: tasks::Resolved,
    ) -> Result<Value> {
        let id = self.next_task_id()?;
        let mut job = Job::new(id, grant, op, self.vault.mcp_log_epoch()?, hint);
        if let Some(group) = &job.task.group {
            job.task.retry_key = operation.retry_key(self.id, group, &args);
        }
        let job = Arc::new(job);
        let worker = {
            let mut jobs = self.jobs.lock().unwrap();
            self.check_open()?;
            ensure!(
                jobs.values()
                    .filter(|j| j.grant.host.id == job.grant.host.id && !j.finished())
                    .count()
                    < 4,
                "host_busy"
            );
            while jobs.len() >= 32 {
                let old = jobs
                    .iter()
                    .find(|(_, j)| j.finished())
                    .map(|(id, _)| *id)
                    .context("client_busy")?;
                jobs.remove(&old);
            }
            jobs.insert(id, job.clone());
            // Register under the admission lock so shutdown cannot finish
            // draining between admitting a job and spawning its worker.
            self.workers.token()
        };
        let background = args["background"] == true || op == "open_session";
        self.changed.notify_one();
        let (tx, mut rx) = oneshot::channel();
        let owner = self.clone();
        let running = job.clone();
        tokio::spawn(async move {
            let _worker = worker;
            let result = tokio::select! {
                biased;
                _=running.stop.cancelled()=>Err(anyhow::anyhow!("cancelled")),
                _=cancel.cancelled(),if !background=>Err(anyhow::anyhow!("cancelled")),
                result=running.execute(&owner,operation,&args)=>result,
            };
            running.finish(&owner, result);
            let _ = tx.send(());
        });
        if !background {
            let guard = job.stop.clone().drop_guard();
            let _ = (&mut rx).await;
            guard.disarm();
        } else if op == "open_session" {
            for _ in 0..100 {
                if job.finished() || job.state.lock().unwrap().input.is_some() {
                    break;
                }
                sleep(Duration::from_millis(20)).await;
            }
        }
        self.verify(&job.grant)?;
        job.command("get_task", &Value::Null)
    }
}

#[cfg(test)]
pub(super) mod tests;
