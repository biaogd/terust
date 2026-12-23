[Terust](../README.md) · English · [简体中文](mcp.md)

# Connect an agent with MCP

Terust defaults to **stdio** and offers optional local **Streamable HTTP**. Both transports use the same tools, grants and local vault as Desktop. The two use independent SSH sessions. An agent can connect while the host has no open tab. It cannot type into your existing tab or inherit its working directory. Changes to remote files or services are visible to other sessions.

MCP is disabled by default. No Cloudflare account or listening TCP port is required. With stdio each client launches a local process.

Each MCP session owns its tasks, live output, interactive shells and SSH connections. Sessions using the same token share host grants, access to authorized historical logs and revocation. Only the originating session can read, write or cancel a live task.

Use each returned integer `task_id` unchanged. IDs can have gaps. A foreign or expired ID returns `task_unavailable`. Discard IDs when reconnecting and check remote state before retrying work. Turning MCP off invalidates all sessions even if you immediately turn it back on.

For stdio on Windows, point the client at the full path of `terust.exe` with the argument `mcp`. Desktop and the client must use the same Windows account and vault. They exchange activity and approvals over a local named pipe. Configuration files installed by Terust grant access only to the current user.

## Connect Codex

1. Move Terust to its intended location first. Choose **Settings → MCP → Connect Codex**. Review the destination before confirming. Terust enables MCP, creates or reuses a client and merges the server entry into the user configuration.
2. Restart Codex and call `list_hosts`. A new client should receive an empty list. This is a successful connection with no grants.
3. [Grant access](#grant-access) to one test host. Call `list_hosts` again and check that only the expected host appears. With **Ask Before Changes**, `uptime && id -un` runs automatically. Try `printf hello; sleep 1` to test one-time approval of a batch.
4. Review the call in [Agents → Activity](#grouping-calls-in-agents). When finished, turn off **Enable host access** and save it. Revoke the whole client if you no longer use it.

## Optional local HTTP

Use [stateful Streamable HTTP](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports) to connect multiple agents without a helper process per client. [Back up your vault](guide.md) before using v0.2.5. Releases through v0.2.2-beta.2 cannot open a v32 database.

1. Enable MCP in **Settings → MCP**, then choose **Start HTTP**. Confirm **Local HTTP · Running**. The only endpoint is `http://127.0.0.1:47861/mcp`. If the port is busy, check which program owns it before selecting **Retry**. Another local process could claim this port while Desktop is closed. Use this only on trusted machines, never forward the port and prefer stdio on shared computers.
2. Set **Setup transport** to HTTP and choose Codex, Claude Code or Cursor from the agent menu. Choose Connect or **Switch to HTTP** and verify the client identity and file path. Terust writes only after confirmation and preserves the client's grants. Restart the agent and call `list_hosts`. Starting the listener alone never edits an agent configuration.
3. For manual clients, create one identity per agent in **Manage clients**. **Copy URL** and **Copy Instructions** omit credentials. Use **Copy Token** privately to supply `Authorization: Bearer <private token>` on every request. Never put a token in the URL.
4. Keep Desktop running. Closing Settings is safe. **Stop HTTP** closes HTTP sessions and cancels their jobs while leaving stdio available. Disabling MCP invalidates both transports and resets the HTTP switch. To return to stdio choose **Switch to stdio**, confirm and restart the client.

Expect 401 for missing or invalid credentials, 403 for a mismatched host or origin and 404 for an unknown or foreign session. Initialize a fresh session after a restart. Check prior command results before retrying. Idle sessions normally expire after about five minutes once event streams close.

## Grant access

With **Ask Before Changes**, requests appear in a floating panel in the main Terust window and Settings. The terminal keeps keyboard focus. Check the agent, target, SSH user and full command or file operation, scrolling if needed. Click **Allow Once** or **Deny**. The decision applies to one request across all windows.

The panel explains why approval is needed. Red highlights mark potential changes, user switches and output redirections that need review. Amber highlights mark scripts, disabled tool queries and other operations that could not be verified as read-only. For example, in `uptime; systemctl restart web; pwd` the service command is highlighted. Checks include branches that may be skipped. If parsing fails or exceeds its limits, review the entire request.

**Allow Once** authorizes the full original request, including unmarked text. Mandatory approval, shared snippets, remote file changes and local uploads have their own explanations. Highlighting is local. External review is off by default. Older MCP processes still show the original request without highlights.

Drag the header to move the panel. Use the arrows to switch requests. Click × to hide the panel, then click the shield count in the title bar or **Review** in Agents to reopen it. Each request expires independently after 90 seconds, even when hidden. Restart older MCP clients to load the version that reports time remaining.

### Background approval alerts on macOS

In Terust.app, open **Settings → MCP**, select **Notify me of pending approvals**, and allow macOS notifications when prompted. This preference is off by default and stays on this Mac. If you previously denied permission, enable alerts under **System Settings → Notifications → Terust** and return to MCP settings. Sound and Focus follow your macOS settings.

When Terust is in the background, hidden, or minimized, each new request gets one notification. The title identifies the client, for example **Codex · Approval required**. The body shows the operation and task name, such as **Upload file · Deploy orders API**. An unnamed task shows its number instead. Click a notification to review the matching request in Terust. Dismissing the notification leaves the request pending. A decision, cancellation, or timeout removes the alert. In the foreground, Terust shows the in-app panel only.

Client and task names may appear on the lock screen. Keep both free of sensitive information. Terust never builds titles from commands, host addresses, paths or output.

### Host access levels

Save the host and SSH username first. Select the client and host in **Settings → MCP → Host access**. You can also start at **MCP Access → Manage** in a saved host.

If trust is missing, click **Verify Host**. Terust performs a key exchange without sending login credentials or opening a shell. Compare the host, port, algorithm and SHA256 fingerprint with a trusted source. Select **Trust Host** only after they match. If a synced fingerprint conflicts with the server, investigate the change first.

Turn on **Enable host access**, choose an access level, select **Save Access** and confirm. Turning the switch off and saving revokes the grant. Restart stdio clients after upgrading so they use the new rules.

| Level | Scope |
| --- | --- |
| Read Only | Built-in checks and permitted SFTP reads. Rejects other commands with `read_only`, blocks snippets, interactive shells, file changes and log annotations. |
| Ask Before Changes | Default when enabling a host. Built-in checks and permitted SFTP reads run automatically. Jev can optionally clear additional read-only diagnostics. Other commands, shared scripts and SFTP changes require one approval. |
| Full Access | Allows arbitrary commands and an independent interactive shell as the SSH user. |

Existing Vault v32 grants keep their restrictions under **Ask Before Changes → Advanced options**. **Require approval for every command** also prompts for built-in checks. **Allow only shared snippets** disables ordinary commands and runs explicitly shared scripts without prompting. These options are mutually exclusive. Sharing permits reading the script. Editing it invalidates the grant for that script. Both options require approval for SFTP writes.

SFTP and log access start off. Enable SFTP for an absolute remote folder. Writes, uploads and renames follow the host level. A previous read-only SFTP limit stays in place until you toggle SFTP off and back on. Local file uploads always require one confirmation per file. Restricting SFTP cannot constrain a shell. Use a dedicated remote account with only the permissions required. **Apply to Group** overwrites the selected group's existing grants as one operation. New or moved hosts require separate approval.

### Optional Jev review

In **Settings → MCP → AI Command Review**, enter a TypeSafe API key and click **Enable Jev**. This immediately applies to all agents and hosts using standard **Ask Before Changes** on this device. Terust encrypts the key with the device’s Vault key. Click **Disable and forget key** to stop review and remove the saved key.

1. Local rules check the whole batch first. Known checks run immediately. Changes, privilege escalation, arbitrary scripts, disabled tools, paths outside the grant and requests that cannot be safely rebuilt go directly to you for approval.
2. For [eligible diagnostics](../crates/automation/src/readonly/shell/fallback.rs), Terust sends the remaining unverified steps to TypeSafe’s `jev-latest` in one request. Templates preserve validated flags, sampling intervals, counts, line limits, output columns and pipes between adjacent steps under review. For example, `ps -C nginx -o pid,comm | head --lines 3` becomes `ps -C PROCESS -o pid,comm | head --lines 3`. Templates omit host details, ports, process names and IDs, service and container names, paths, search strings and output.
3. Only a [Choice](https://docs.typesafe.ai/primitives/choice) of `read_only` with `confidence > 0.90` clears the locally rebuilt plan. A score of exactly 0.90, a review decision, a 2-second timeout, a rejected key or an invalid response brings up one prompt with the reason and original batch. Nothing runs before approval.

Each request can contain up to 16 diagnostic templates. Adjacent shell pipeline stages count separately even when shown on one line. Examples include the following queries.

- **System checks** include bounded samples such as `vmstat 1 5`, `iostat -xz 1 3` and `mpstat -P ALL 2 3` with intervals of 1–5 seconds and 1–6 samples. Other examples include `lsof -i :443`, `nginx -v` and `journalctl -u nginx --utc -n 50`. Port lookups use numeric addresses and ports.
- **Granted files** support `wc -l app.log`, `grep -ic ERROR app.log`, `grep -v DEBUG app.log | tail --lines 20` and `head -20 app.log | sort | uniq -c`. Terust applies limited text filters locally. Paths, search strings and file contents stay between your device and the host.
- **Authorized tools** accept equivalent spellings such as `git log -1 --oneline`, `docker container ls -a` and `kubectl get pods --output=wide`. The existing repository, container log and cluster restrictions still apply. Jev cannot authorize ungranted tools, arbitrary scripts or HTTP requests.

The optional 5-minute cache starts off. It reuses positive decisions in memory only for identical commands in the same session with unchanged grants and settings. Local checks still run every time. Jev leaves **Read Only**, mandatory approval, snippets-only access, **Full Access**, shared scripts, file changes and local upload approvals unchanged.

### Built-in checks

One `exec` can run a batch of built-in checks with a shared timeout, output and shell exit code.

```sh
set -e
uname -m; pwd; id -un
systemctl show web-service -p ActiveState -p MainPID
if systemctl is-active --quiet web-service; then
    journalctl -u web-service --since "10 minutes ago" -n 100 | grep -Ei 'warn|error' || true
fi
```

The [parser](../crates/automation/src/readonly/shell.rs) checks every argument and branch before dispatch, including branches that might be skipped. One change or unsupported operation blocks the entire batch in **Read Only** or requests one approval for the original batch in **Ask Before Changes**. No prefix runs before approval. Once dispatched, normal shell execution and exit rules apply. Errors do not roll back earlier operations.

- Supported syntax includes newlines, semicolons, `&&`, `||`, groups, comments, static quotes, simple `if/elif/else`, `test`, unary brackets, `set -e`, `set -u` and `set -eu`. Only `2>&1` and stdout or stderr redirects to `/dev/null` qualify.
- The input limit is 8192 bytes. Automatic checks allow up to 64 simple commands, 32 words per command and four filters per pipeline. Filters include restricted forms of `grep`, `head`, `tail`, `wc`, `cut`, `sort`, `uniq`, `tr`, `sha256sum`, `md5sum`, `sed -n '1,100p'`, `awk 'NR<=10'` and `awk '{print $1,$2}'`.
- Top-level literal assignments, fixed-list loops such as `for svc in nginx redis; do systemctl is-active "$svc"; done` (32 iterations total), simple `case` arms and limited `[[ … ]]` tests are supported. Dynamic loops, arbitrary substitutions, functions and unknown options still require review or are denied.
- The [rules](../crates/automation/src/readonly.rs) require specific properties for `systemctl show`. A single PID from that command or `pgrep` can feed `ps -p`, as in `P=$(systemctl show nginx -p MainPID --value); ps -p "$P" -o pid,comm,etime`. Failed queries and invalid or multiple PIDs stop the batch with exit code 125.

#### Directory and optional queries

With SFTP enabled, one `exec` can combine system checks and [file queries](../crates/automation/src/files/inspect.rs) in order. For example, the local rules can handle this batch when the granted directory is `/srv/app`.

```sh
set -e
uname -a
cd /srv/app
ls -lah
if test -f app.log; then tail -n 20 app.log; fi
df -h
```

Mixed batches support newlines, semicolons, `&&`, `||`, simple `if/else` and an initial `set -e`. Steps share one task, output limits and timeout. System queries use separate SSH exec channels with file operands limited to specific system paths. Application files go through SFTP. The virtual working directory starts at the granted root and allows one initial `cd`. This directory change applies only to file operations. File contents never feed a remote shell. Listings and metadata use simplified formats. Terust supports file tests, reads, checksums and searches such as `find . -maxdepth 2 -type f -name '*.log'`. It rejects parent paths and out-of-scope reads and never follows symlinks. Reads are capped at 512 KiB per file, checksums stream, and traversal is limited to eight levels and 500 entries. An SFTP error stops the batch without a shell retry.

For example, `uptime; grep -c ERROR app.log; vmstat 1 3` needs one Jev review covering two templates. With Jev off or no positive decision, standard **Ask Before Changes** asks for approval of the entire batch before the first step. **Read Only** only accepts batches fully covered by local rules.

Enable [optional queries](../crates/automation/src/readonly/tools.rs) per client and host in **Settings → MCP → Host access → Advanced options**. They default to off for new and existing grants. Agents can check `queries` in `get_host`.

- Docker uses the local `/var/run/docker.sock` for `ps`, `images`, `stats --no-stream`, `info`, `version` and selected inspect fields. Logs require separate permission and `--tail`.
- Git requires SFTP access to a trusted repository root with the same path in SSH and SFTP. Supported forms include `status`, `log -n 10`, `branch --show-current`, `rev-parse HEAD`, `diff --stat` and `show --stat`. External filters, includes and unknown local configuration are rejected.
- Kubernetes pins a context and namespace in a trusted remote `/etc/terust/kubeconfig`. Use read-only credentials. Supported queries include `get pods`, `get services` and `get deployments`. Pod logs require separate permission and `--tail`. Secrets, cross-namespace requests, remote execution and changes never qualify for automatic approval.

Terust rebuilds approved queries and runs external tools with a clean environment and system search path. Checks depend on a trusted Unix login shell, `/usr/bin/env` and system utilities. Missing programs do not trigger a retry with the original command. Process arguments and logs may contain sensitive data. Enforce strict read-only access on the server.

The agent does not use an interactive Desktop login. Preapproved tasks can run with Desktop closed when credentials are available without a prompt. Keep Desktop open for approvals. Changes to the endpoint, effective port, authentication method or trusted fingerprint can require another grant.

## Access through jump hosts

Back up your vault before opening it with v0.2.5. It upgrades older databases to v32. Releases through v0.2.2-beta.2 cannot open the upgraded vault.

1. Configure Host Chaining on the destination in Hosts. Save a username and credentials that work without prompts for every hop. Connect to the destination in Hosts to verify and save each SSH fingerprint. MCP Settings skips direct probes for chained destinations.
2. Select the destination in **Settings → MCP → Host access**. Use **Check again** to refresh trust. Review the destination and ordered jump hosts, choose an access level and confirm **Save Access**.
3. Check **Agents → Host access** for the granted destination. The agent needs only this grant to connect through the gateways. Running commands on a gateway requires a separate grant. **Apply to Group** grants individual access to every member, including gateways in the same group.

Both stdio and local HTTP use these grants. Changes to the route or gateway identity require a new grant. Failed forwarding, an unreachable gateway or a fingerprint mismatch stops the connection without a direct retry.

## Other agents

Open **Settings → MCP → Manage clients** and create a separate client with **Add Client**. Use **Install…** for a supported client, or configure another application manually. The example below uses stdio.

1. In **Manual setup**, use **Copy Instructions** for a token-free template. Check the local executable path and keep `mcp` as its only argument. Preserve `TERUST_DATA_DIR` if provided.
2. Enable MCP and confirm which client's name appears in **Manual setup**. Use **Copy Token** to fill `TERUST_MCP_TOKEN` directly in that client's private configuration. The example below is a placeholder for clients using `mcpServers`.
3. Restart the agent, call `list_hosts` and grant access separately. Sharing a token also shares grants and revocation.

The example uses the macOS app path. For the Ubuntu package, use `/usr/bin/terust`. On Windows, expand `%LOCALAPPDATA%\Programs\Terust\bin\terust.exe` to the full path for your account. Escape backslashes in JSON or copy the command from **Manual setup**.

```json
{
  "mcpServers": {
    "terust": {
      "command": "/Applications/Terust.app/Contents/MacOS/Terust",
      "args": ["mcp"],
      "env": { "TERUST_MCP_TOKEN": "REPLACE_PRIVATELY" }
    }
  }
}
```

Only **Copy Instructions** is intended to be shared with an agent in chat. **Copy JSON**, TOML and tokens can contain credentials. Keep them out of projects, screenshots and support requests.

| Client | User configuration used by Terust |
| --- | --- |
| Codex | `~/.codex/config.toml` or `CODEX_HOME/config.toml` |
| Cursor | `~/.cursor/mcp.json` |
| Claude Code | `~/.claude.json` or `CLAUDE_CONFIG_DIR/.claude.json` |

## Connection status and errors

**Configured** means the saved configuration is valid. **Connected** means there is an active session for this identity. Neither grants host access. After moving the app or restoring a vault, choose **Check again → Repair** when offered. Verify the path and restart the client. A malformed file, symlink or conflicting entry needs review before repair.

| Result | Next step |
| --- | --- |
| `approval_required` or `approval_denied` | Open Desktop to review new requests. Respect a rejected request. |
| `authentication_required` | Check credentials in Desktop. Interactive-only authentication cannot run unattended. |
| `host_key_changed` | Independently verify the server key and review the grant again. |
| `host_not_authorized` or `snippet_not_authorized` | Check the client, host and selected snippet contents. |
| `timed_out` or `cancelled` | Check remote state before retrying. A detached process may still be running. |

## Tools and activity

For `exec` and `run_snippet`, check `outcome` even when `status` is `completed`. A command may exit with a nonzero code. The final result is `success`, `nonzero_exit`, `not_executed` or `unknown`. When a command might have run but its exit code is unavailable, Terust returns `retry_safe: false`. Verify the remote state before retrying. Terust never replays the command automatically.

`cancel_task` and `close_session` return `cancellation` and a `task` summary. Only a newly accepted request (`requested`) sets `cancelled: true`. Other responses are `already_requested`, `finishing` and `already_finished`. Poll `get_task` until `finished` is true. The remote process may outlive the local task. An exit code received before the output stream was interrupted remains available with `truncated: true`.

Activity stores exit codes and error identifiers even with logging disabled. The existing logging settings still control command text and output.

| Purpose | MCP tools |
| --- | --- |
| Inventory | `list_hosts`, `get_host`, `list_groups`, `list_tags`, `get_connection_status` |
| Tasks | `exec`, `list_tasks`, `get_task`, `cancel_task`, `disconnect` |
| Scripts | `list_snippets`, `get_snippet`, `run_snippet` |
| Interactive sessions | `open_session`, `session_write`, `session_read`, `close_session` |
| Files | `list_directory`, `file_stat`, `read_file`, `download_file`, `write_file`, `upload_file`, `rename_file` |
| Logs | `list_logs`, `get_log`, `bookmark_log`, `comment_log` |

Use the integer IDs returned by the list tools. Set `background: true` for a long task and use `task_id` to poll it. Normal commands default to 30 seconds, interactive sessions to one hour, and approvals to 90 seconds. Output is capped at 256 KiB per stream. Use the byte cursor for interactive reads. Files use absolute remote paths. Inline reads and writes are limited to 512 KiB. Directory listings return at most 500 entries. Check `truncated`.

**Agents → Activity** shows live calls and the last 100 summaries. Expand a task and select an operation to inspect the target, operation, result and duration. **Settings → Logs → Personal** enables encrypted local command and output retention for future tasks. The latest 100 content records are retained across clients, plus older bookmarks. Missing output cannot be recovered. File bodies are excluded. A log grant covers only that client's current grant on that host.

Tool results are returned to the calling app and can reach its model provider. Treat remote output as untrusted data. Revoking a client invalidates its token. Remove the stale entry from the corresponding private configuration.

### Upload a local file in one call

Grant SFTP write access to the destination and keep Terust Desktop open. Call `upload_file` once per file. Use the ID from `list_hosts`, an absolute path on the computer running Terust and the complete remote filename under the granted root.

```json
{"host_id":3,"local_path":"/Users/example/build/app.zip","path":"/srv/releases/app.zip","background":true}
```

Review the local file, host, remote path and overwrite option in Terust. Select **Allow Once** within 90 seconds. Each file requires approval even with Full Access. Choose a regular file without symlinks. Replacing a destination requires `overwrite: true`.

Terust streams the file internally. The transfer timeout defaults to one hour and accepts `timeout` in seconds. For background transfers, poll `get_task` with the returned `task_id` until `finished: true`. On success, `written` reports the total bytes. Avoid splitting files or repeating the upload. If disconnected, check the task and remote file first. For inline data, supply `base64` alone instead of `local_path` (512 KiB decoded maximum). Reconnect the MCP client after upgrading to refresh the tool schema.

## Grouping calls in Agents

Terust v0.2.2 adds **Agents** beside SFTP. Restart stdio clients after upgrading to load the new tool schema. The examples below use simulated MCP sessions and tasks.

![Agents overview with Codex checking two API hosts while Claude Code runs integration tests](screenshots/agents.jpg)

**Running now** shows active calls, including approvals. Calls shorter than a refresh interval may only appear in **Activity**. **Needs attention** lists the three latest groups with issues. Select **Review** for more.

Within a group, a successful retry of the same command, script or file operation on the same host and grant clears that failure from the group status. Activity keeps both attempts. Overlapping calls and successes on other targets do not count. Unknown results, timeouts, denials and expired approvals still need attention. Older records lack target identifiers. For those, Terust infers a retry only when the host and grant have exactly two uploads in the group, with `local_file_unavailable` followed by success.

**Host access** and its **All hosts** filter include every saved host for each client. Hosts without a grant show **Disabled**. Select a row to edit that client's permissions for the host in MCP Settings. Use **Activity** on a granted host to see its history. You can also disconnect a session or revoke a client here. Each agent's `list_hosts` response still includes only its authorized hosts.

Within a single MCP session, reuse a unique `task_group_id` across related calls. Add a short `task_name` such as “Deploy orders API” to label them. Both strings are optional and limited to 128 characters each. Keep secrets out of titles. Titles are encrypted with local audit metadata even when Logs is off.

Use these parameters on `list_hosts`, `exec`, `run_snippet`, `open_session` and SFTP file tools. If no explicit ID is present, a Codex thread and turn pair can correlate calls. Matching titles alone have no effect. A group leaves **Running now** once no active calls remain. **Calls complete** applies only to observed operations. Later calls can rejoin the group. Keep using the numeric `task_id` to inspect or cancel a single job. Group cancellation only targets the selected active calls. Future calls and detached remote processes may still run.

In **Activity**, expand **Check background workers**. The same check succeeded on `api-east` and returned **Exit 3** on `api-west`. Select an operation for details. The command previews shown here require **Settings → Logs → Personal** at the time of execution. Enabling it later cannot recover past commands.

![One task expanded to show three operations across two hosts and the failed check on api-west](screenshots/activity.jpg)

## Command line

The same executable accepts one-shot commands. Each invocation needs a private `TERUST_MCP_TOKEN` in its environment and the matching `TERUST_DATA_DIR` if you use a custom directory. Do not put a token in shell history. Adjust the app path to your installation. Use the IDs of an authorized test host and approved snippet in place of 12 and 3.

```sh
app="/Applications/Terust.app/Contents/MacOS/Terust"
"$app" hosts list
"$app" exec 12 "df -h"
"$app" snippet run 12 3
```

The last two commands perform real work on the remote host. Check the target and snippet before running either command. The same client permissions and Desktop approval rules apply.

[Desktop guide](guide.md) · [Security](../SECURITY.md)
