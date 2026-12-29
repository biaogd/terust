[Terust](README.md) · [简体中文](#中文版)

# Terust 0.2.7 · Docker and Monitor over SSH · 2026-12-29

**Back up your vault before upgrading.** Finish transfers and quit Terust and all MCP clients. Terust 0.2.7 keeps the v32 vault format used by 0.2.6. Restart your MCP clients after installation.

- **Docker and Monitor** are included. Open **Plugins** in the SSH toolbar to use your existing connection. Manage plugins in **Settings → Plugins**.
- **Docker** lists containers, images, volumes and networks. View logs or open a shell inside a running container. If access to the default Docker socket is denied, the plugin can retry with passwordless `sudo -n docker`.
- **Monitor** charts CPU, memory, network and disk I/O on Linux. Select a peak to see processes and filesystem usage from the same sample.
- **Plugin permissions** take effect when a plugin is enabled. Plugins can run SSH commands within their declared permissions without further prompts. Only install and enable plugins you trust.
- **Plugin development** now uses SolidJS and TSX with native controls, incremental updates and a shared QuickJS runtime.

# Terust 0.2.6 · MCP inspections and scrollable connection logs · 2026-12-23

**Back up your vault before upgrading.** Finish transfers and quit Terust and all MCP clients. Terust 0.2.6 keeps the v32 vault format used by 0.2.5. Restart your MCP clients after installation.

- **MCP inspections** can combine system checks and file queries in one `exec` call. With SFTP enabled, an agent can check disk space and read a log in an authorized directory in sequence. Terust checks the batch before it starts and applies one timeout across all steps.
- **Optional Jev review** covers more diagnostics, including resource samples, port lookups and log filters. Redacted templates retain useful options, numeric limits and pipeline structure. Under Ask Before Changes, automatic approval still requires a read-only decision with confidence above 90%. Read Only continues to use local rules alone.
- **Connection logs** now scroll horizontally and vertically in Show logs and Connection failed. You can read the end of long lines and copy the entire log.

# Terust 0.2.5 · SSH diagnostics and MCP command review · 2026-12-23

**Back up your vault before upgrading.** Finish transfers and quit Terust and all MCP clients. Terust 0.2.5 keeps the v32 vault format used by 0.2.4. Restart your MCP clients after installation.

- **SSH diagnostics** show which connection step failed and include the available error details in the connection log.
- **MCP command review** checks a whole batch, including pipelines, conditions and supported variables. Approval requests explain why review is needed and highlight commands to check. Approving a request still authorizes the entire batch.
- **Optional Jev review** is off by default. With Ask Before Changes, you can use **Settings → MCP** to send redacted diagnostic templates to TypeSafe. Terust automatically runs the locally prepared checks only when Jev classifies them as read-only with confidence above 90%. Lower scores, a score of exactly 90%, timeouts and errors require approval. Read Only and mandatory approvals keep their existing rules.
- **Settings** uses more compact controls. The sync setup button now sits beside the vault description.

# Terust 0.2.4 · MCP approval notifications and Settings · 2026-12-22

**Back up your vault before upgrading.** Finish transfers and quit Terust and all MCP clients. Terust 0.2.4 keeps the v32 vault format used by 0.2.3. Restart your MCP clients after installation.

- **macOS approval notifications** are off by default. Enable **Settings → MCP → Notify me of pending approvals** to receive a notification when Terust is in the background, hidden or minimized. Click it to review the request in Terust. You still decide whether to approve it in the app.
- Notifications show the agent, operation and task name or number. Task names can appear on the lock screen. Keep sensitive details out of them.
- **Settings** aligns the host and access level menus, keeps the checkmark on the right and shortens long names to fit. Open **Settings → Sync** or click the cloud icon to manage sync. The separate macOS application menu entry has been removed.

# Terust 0.2.3 · MCP host access and task retries · 2026-12-22

**Back up your vault before upgrading.** Finish transfers and quit Terust and all MCP clients. Terust 0.2.3 keeps the v32 schema used by 0.2.2. Restart MCP clients after installing. Older versions cannot read the new access levels. To roll back after saving those levels, restore your backup.

- **MCP host access** now has an enable switch and three levels. Read Only permits built-in checks and authorized SFTP reads. Ask Before Changes runs checks such as `uptime` and `df -h` automatically and asks before other commands, shared scripts and file changes. Full Access allows an interactive shell. New hosts remain hidden until you grant access.
- Existing per-command approval and snippets-only grants remain under **Advanced options**. SFTP retains existing read-only limits. Uploading a local file still requires one confirmation per file.
- **Agents** now clears a failed step from the task status after a successful retry on the same target. Activity keeps the original error. Unrelated checks do not clear the failure.

# Terust 0.2.2 · Agents, jump hosts and file uploads · 2026-12-21

**Back up your entire vault directory before upgrading.** Finish transfers and agent tasks, quit Terust and all MCP clients, and keep access to your system keychain. Desktop, MCP and the CLI can each migrate older vaults to v32. Beta.3 already uses v32. To roll back to v0.2.1, beta.1 or beta.2, restore your pre-upgrade backup.

- **Upload local files in one MCP call.** Pass `local_path` and the remote filename to `upload_file`. Review both paths and the overwrite option in Terust, then approve once per file. Terust streams the file over SFTP. For long transfers, use `background: true` and poll `get_task`. The 512 KiB limit still applies to inline Base64.
- **Agents** groups operations across hosts, shows active tasks and lets you review requests from any tab. **Host access** lists all saved hosts. Agents see only the destinations you authorize.
- Use **Host Chaining** for SSH, SFTP, port forwarding and MCP. Verify each fingerprint in Hosts before granting access to a destination. A failed hop stops the connection without a direct retry.
- **Hosts** adds batch SSH connections, startup snippets, agent forwarding, proxies, environment variables, terminal encodings and consistent field sizes in Host Details. Use interactive Telnet only on trusted networks because it sends data in plain text.
- Pair an OpenSSH user certificate with its key. Touch-based FIDO2 credentials require FIDO2-enabled OpenSSH on macOS or Linux. PIN enrollment and resident key discovery are unavailable. Physical keys still need verification.
- **Mosh** requires a direct UDP path, UTF-8, a local `mosh-client` and a remote `mosh-server`. Use SSH for proxies and jump hosts.
- Vim mouse scrolling now respects mouse mode. Copying hides concealed text. Terust blocks multiline pastes when bracketed paste is off. SSH reconnects retain scrollback and reset terminal modes.

# Terust 0.2.2-beta.3 · Jump hosts and connection options · 2026-12-21

**Back up the entire vault directory before upgrading.** Quit Terust and all MCP clients first. Keep access to your system keychain. Desktop, MCP and the CLI can each upgrade the vault to v32. To return to beta.2 or an earlier release, restore your backup.

- Configure **Host Chaining** for SSH, SFTP, port forwarding and MCP. Verify each fingerprint in Hosts before granting MCP access to the destination. If a hop fails, the connection stops without a direct retry.
- **Agents → Host access** shows every saved host, including those marked **Disabled**. Select a row to edit the grant. Agents can still see only the hosts you authorize.
- Hosts now supports batch SSH connections, startup snippets, agent forwarding, proxies, environment variables and terminal encodings. Use **Connect** to open an interactive Telnet session on a trusted network. Telnet sends data in plain text.
- Pair an OpenSSH user certificate with its key or register a touch-based FIDO2 credential on macOS or Linux with FIDO2-enabled OpenSSH. PIN enrollment and resident key discovery are unavailable. Physical security keys still need testing.
- Enable **Mosh** on a direct connection with UTF-8, UDP access, a local `mosh-client` and a remote `mosh-server`. Use SSH for proxies and jump hosts.

# Terust 0.2.2-beta.2 · Agents and terminal fixes · 2026-12-18

**Back up your vault first.** Quit Terust and all MCP clients. Back up the complete vault directory and retain access to your system keychain. Desktop, MCP and the CLI can each migrate the vault to v30. To return to v0.2.1 or earlier, restore your pre-upgrade backup.

- **Agents** groups related MCP calls across hosts. Expand a task in **Activity** to check each operation and exit code. Approve requests from any tab.
- Vim receives mouse wheel events when mouse reporting is enabled. Exiting Vim restores normal terminal scrollback.
- Copying terminal text replaces concealed characters with spaces. When bracketed paste is off, Terust blocks an entire paste containing a line break, including a trailing return.
- SSH reconnects keep scrollback and reset terminal modes before the new shell starts. Terust never replays previous input.

# Terust 0.2.2-beta.1 · Agents preview · 2026-12-17

**Preview for testing.** Back up the entire vault directory and keep access to your system keychain before opening this build. Quit Terust and all MCP clients first. Desktop, MCP and CLI can each migrate the vault to v30. To return to v0.2.1 or earlier, restore the pre-upgrade backup.

- Open **Agents** beside SFTP to see connected clients, running tasks and requests that need attention. Review commands in the floating approval panel from any tab.
- Expand a task in **Activity** to inspect its hosts, operations, results and timings. Search by client or host. Filter connections in **Host access** before disconnecting a host or revoking a client.
- MCP clients can supply `task_group_id` and `task_name` to group calls within a session. Task titles are encrypted locally even with Logs off. Keep secrets out of titles. Recording command output remains opt-in.

# Terust 0.2.1 · SSH compatibility · 2026-12-17

- Terust now prefers hybrid ML-KEM with X25519 when the server offers it. Both SNTRUP761/X25519 names are supported.
- Servers that require NIST ECDH, SHA-2 Diffie-Hellman or AES-128-GCM can now connect. Host verification, terminals, SFTP, port forwarding and MCP use the same SSH preferences.
- No configuration changes are needed. The vault format stays at v29. If upgrading from v0.1.6 or earlier, back up your vault before opening it and keep access to your system keychain.

# Terust 0.2.0 · Isolated MCP sessions and optional local HTTP · 2026-12-16

**Before upgrading**, finish transfers and agent tasks, quit Terust and all MCP clients, and back up the entire vault directory. Keep access to your system keychain. Opening the vault in Desktop, MCP or the CLI migrates it to schema v29. To roll back to v0.1.6 or earlier, restore the pre-upgrade backup.

- **stdio remains the default.** Existing client configurations stay unchanged. Each MCP session owns its SSH connections, tasks, approvals and live output, even when two sessions share a client identity.
- **Settings → MCP** now supports Codex, Claude Code and Cursor setup, configuration checks and explicit transport switching. Review the identity and file path before confirming. Restart the agent after installation.
- **Optional local HTTP** lets multiple agents connect to Desktop without a helper process per agent. Choose **Start HTTP** on a trusted computer and keep Desktop running. The listener is off by default and binds only to `127.0.0.1:47861`. Use a separate token for each agent and never forward the port.

# Terust 0.1.6 · Resumable SFTP transfers and file permissions · 2026-12-16

- Pause and resume individual SFTP uploads and downloads while Terust stays open. With **Settings → Terminal → Autoreconnect** enabled, interrupted transfers retry automatically and verify the partial file before continuing.
- The transfer queue shows direction, bytes transferred, speed, time remaining and the retry countdown. Verification has its own percentage.
- SFTP uploads and remote copies preserve ordinary Unix permissions subject to server policy. When replacing a remote file, Terust keeps its existing permissions, owner and group or stops the replacement.
- Fixed clicks near the top of the SFTP and Vaults tabs on macOS.

# Terust 0.1.5 · MCP command results and terminal memory · 2026-12-16

**Before upgrading**, finish transfers, quit Terust and its MCP clients, and back up the entire vault directory. Keep access to your system keychain. Terust migrates local vaults to schema v27. To roll back to v0.1.4, restore the pre-upgrade backup.

- MCP commands and snippets report success, nonzero exit, no execution or an unknown result. Activity shows the exit code or error even when transcript logging is off.
- After a disconnect, timeout or cancellation, check the remote state before retrying an unknown result. Terust keeps received output and does not replay the command. Cancelling a task leaves other channels on the same SSH connection open.
- Terminal scrollback releases spare memory in batches after resizing stops. The history limit stays at 10,000 lines.

# Terust 0.1.4 · SSH reconnection and compact tabs · 2026-12-16

- Desktop SSH sessions detect network changes on macOS, Windows and Linux. With automatic reconnection enabled, Terust checks the connection and can reconnect in the same tab. Previous output stays visible. Terust does not replay input.
- The active tab stays in view as the window shrinks. Use **…** to search tabs when the tab bar fills up. Hover over the sync icon to see its status and last successful sync time.
- Linux x86_64 now has a tar.gz archive alongside the Ubuntu DEB. The archive requires glibc 2.39+ and desktop libraries. Update archive installations manually.

# Terust 0.1.3 · Floating MCP approvals · 2026-12-14

- [Review MCP commands](docs/mcp.en.md#grant-access) in a floating panel without interrupting terminal input. Switch between requests or reopen the panel from the shield icon. Restart MCP clients after upgrading to see each 90-second countdown.
- Fixed premature truncation of host names when resizing the window or opening the host editor.

# Terust 0.1.2 · Signed updates and terminal completion · 2026-12-14

- [Install v0.1.2](https://github.com/biaogd/terust/releases/tag/v0.1.2) manually once. Packaged builds check GitHub daily for stable versions. Open **Settings → Version** to check manually or turn off daily checks.
- Review release notes, skip a version or cancel a download. Terust verifies the Ed25519 manifest signature, installer size and SHA-256 before installation and warns about active work before quitting.
- Focused local and SSH terminals now send Tab and Shift+Tab to the shell. Autocomplete and history preferences are unchanged.

# Terust 0.1.1 · Windows and Ubuntu installers · 2026-12-14

- [Download v0.1.1](https://github.com/biaogd/terust/releases/tag/v0.1.1) for Windows x64, Ubuntu 24.04 amd64 or Apple Silicon macOS. See [installation and checksums](docs/release.md).
- Windows adds ConPTY, DPAPI and local MCP named pipes. Linux supports X11 and Wayland, with Secret Service for the vault key.
- New Windows and Linux profiles use PC hotkeys. Saved bindings are preserved. The terminal still sends Ctrl+C to the shell.
- The release now includes shared license notices and dependency sources for all three platforms.

# Terust 0.1.0 · First preview · 2026-12-13

The [first release](https://github.com/biaogd/terust/releases/tag/v0.1.0) includes an Apple Silicon DMG with an ad hoc signature and no Apple notarization. See the [desktop guide](docs/guide.md) to build from source.

- Open SSH sessions, organize hosts and groups, transfer files and use local, remote or dynamic forwarding.
- Keep data on this Mac or pair devices through a personal Cloudflare Worker and D1 database.
- Connect local MCP clients with separate grants per host. MCP is disabled initially.
- Terminal settings and host previews now share 64 Terust palettes. Old theme names map to new colors without rewriting the saved name on read.
- Back up your vault before upgrading to schema v26. Keep databases, invitations, recovery codes and MCP tokens out of source control.

## 中文版

**Terust 0.2.7 通过 SSH 使用 Docker 和 Monitor · 2026-12-29**

**升级前请完成传输，退出 Terust 和所有 MCP 客户端，并备份整个 Vault。** 0.2.7 沿用 0.2.6 的 Vault v32 格式。安装后请重启 MCP 客户端。

- **内置 Docker 和 Monitor**。在 SSH 工具栏打开 **Plugins** 即可复用当前连接。在 **Settings → Plugins** 中管理插件。
- **Docker** 支持管理容器、镜像、卷和网络，查看日志或直接进入运行中的容器。默认 Docker 套接字拒绝访问时，插件可以用免密 `sudo -n docker` 重试。
- **Monitor** 实时显示 Linux 主机的 CPU、内存、网络和磁盘 I/O 曲线。选中峰值即可查看同一时刻的进程和文件系统占用。
- **插件权限**在启用时生效。插件可以在声明的权限范围内执行 SSH 命令，运行时不再逐条弹窗。请只安装和启用你信任的插件。
- **插件开发**统一使用 SolidJS 和 TSX，支持原生控件、增量更新和共享 QuickJS 运行时。

**Terust 0.2.6 MCP 混合巡检与连接日志滚动 · 2026-12-23**

**升级前请完成传输，退出 Terust 和所有 MCP 客户端，并备份整个 Vault。** 0.2.6 沿用 0.2.5 的 Vault v32 格式。安装后请重启 MCP 客户端。

- **MCP 混合巡检**支持在一次 `exec` 调用中依次执行系统检查和文件查询。例如，启用 SFTP 后，Agent 可以先检查磁盘空间，再读取授权目录中的日志。Terust 在开始前检查整批命令，所有步骤共用一个超时时限。
- **可选的 Jev 只读复核**覆盖更多资源采样、端口查询和日志过滤命令。脱敏模板会保留相关选项、数值限制和管道结构。在 Ask Before Changes 下，Jev 仍需判定为只读且置信度高于 90% 才能自动放行。Read Only 仍只使用本地规则。
- **连接日志**在 Show logs 和 Connection failed 中支持横向和纵向滚动，长行可以滚到行尾，Copy logs 仍会复制完整日志。

**Terust 0.2.5 SSH 连接诊断与 MCP 命令审批 · 2026-12-23**

**升级前请完成传输，退出 Terust 和所有 MCP 客户端，并备份整个 Vault。** 0.2.5 沿用 0.2.4 的 Vault v32 格式。安装后请重启 MCP 客户端。

- **SSH 连接诊断**标出失败阶段，并在连接日志中显示可获取的具体错误。
- **MCP 命令审批**会检查整批命令，支持管道、条件组合和部分变量。审批时展示原因并高亮需要核对的命令。点击允许仍会授权整批命令。
- **Jev 只读复核**默认关闭。使用 Ask Before Changes 时，可在 **Settings → MCP** 中启用，将本地规则未确认的受限诊断模板脱敏后交给 TypeSafe。只有 Jev 判断为只读且置信度高于 90% 时，才自动执行本地重建的检查。置信度等于或低于 90%、超时或出错时仍需审批。Read Only 与逐条审批的规则保持不变。
- **Settings** 统一了按钮、输入框和下拉框的尺寸，同步设置按钮与 Vault 说明改为同排显示。

**Terust 0.2.4 MCP 审批通知与设置页优化 · 2026-12-22**

**升级前请完成传输，退出 Terust 和所有 MCP 客户端，并备份整个 Vault。** 0.2.4 沿用 0.2.3 的 Vault v32 格式。安装后请重启 MCP 客户端。

- **macOS 审批通知**默认关闭。在 **Settings → MCP** 勾选 **Notify me of pending approvals** 后，Terust 处于后台、隐藏或所有窗口最小化时，会为新审批发送系统通知。点击通知可在 Terust 中查看请求，仍需在应用内确认或拒绝。
- 通知显示 Agent、操作和任务名。没有任务名时显示任务编号。任务名可能出现在锁屏上，请勿包含敏感信息。
- **设置页**的主机和权限下拉框等宽对齐，选中标记移到右侧，长名称自动省略。同步管理改为 **Settings → Sync**，也可点击主窗口云朵图标进入。macOS 应用菜单已移除单独的同步项。

**Terust 0.2.3 MCP 主机权限与任务重试 · 2026-12-22**

**升级前请完成传输，退出 Terust 和所有 MCP 客户端并备份整个 Vault。** 0.2.3 沿用 0.2.2 的 Vault v32。安装后请重启 MCP 客户端。旧版无法识别新增的权限档位，保存新档位后如需回退，请恢复升级前的备份。

- **MCP 主机权限**增加独立启用开关。Read Only 仅允许内置巡检和已授权的 SFTP 读取。Ask Before Changes 自动放行 `uptime`、`df -h` 等巡检，其他命令、共享脚本及文件变更需要审批。Full Access 允许交互式 Shell。新主机在授权前对 Agent 不可见。
- 原有逐条审批和仅脚本授权保留在**高级选项**中。已有的 SFTP 只读限制继续生效。本机文件上传仍按文件确认一次。
- **Agents** 中，针对同一目标的重试成功后，先前失败的步骤不再影响任务总状态。Activity 保留原始错误，其他无关检查的成功不会清除该失败。

**Terust 0.2.2 Agents、跳板链和文件上传 · 2026-12-21**

**升级前请先完成文件传输和 Agent 任务，退出 Terust 和所有 MCP 客户端，备份整个 Vault 目录并保留系统凭据库的访问权限。** 桌面端、MCP 和命令行都可能将旧库升级到 v32。beta.3 已使用 v32。回退至 v0.2.1、beta.1 或 beta.2 时请恢复升级前的备份。

- **MCP 上传一个本机文件只需调用一次。** 调用 `upload_file` 时传入 `local_path` 和远端文件名，在 Terust 核对路径和覆盖选项，按文件确认一次。Terust 通过 SFTP 流式上传。大文件可设置 `background: true`，用 `get_task` 查询结果。内联 Base64 仍限 512 KiB。
- **Agents** 可按任务汇总跨主机操作，查看运行状态，并在任意标签页审批请求。**Host access** 列出所有已保存主机，Agent 只能看到获授权的目标。
- SSH、SFTP、端口转发和 MCP 支持**跳板链**。向 MCP 授权目标前，请先在 Hosts 逐跳核对指纹。任一跳失败时连接停止，不会自动改用直连。
- **Hosts** 支持批量 SSH 连接、启动片段、Agent 转发、代理、环境变量和终端编码，并统一了 Host Details 同级字段的字号。交互式 Telnet 明文传输数据，请仅在可信网络使用。
- 可为密钥绑定 OpenSSH 用户证书。macOS 和 Linux 上的触摸式 FIDO2 凭据需要支持 FIDO2 的 OpenSSH。暂不支持 PIN 注册和驻留密钥发现，真实硬件仍待验证。
- **Mosh** 需要 UDP 直连、UTF-8、本机 `mosh-client` 和远端 `mosh-server`。使用代理或跳板时请选 SSH。
- Vim 滚轮跟随鼠标模式切换，复制时遮盖隐藏文字，未开启括号粘贴时拦截含换行的粘贴。SSH 重连保留回滚历史并重置终端模式。

**Terust 0.2.2-beta.3 跳板链与主机连接选项 · 2026-12-21**

**升级前请先退出 Terust 和所有 MCP 客户端，备份整个 Vault 目录，并保留系统凭据库的访问权限。** 桌面端、MCP 和命令行都可能将 Vault 升级至 v32。回退到 beta.2 或更早版本需要恢复升级前的备份。

- SSH、SFTP、端口转发和 MCP 均支持跳板链。请先在 Hosts 逐跳核对指纹，再向 MCP 授权目标主机。任一跳失败时连接停止，不会自动改用直连。
- **Agents → Host access** 列出所有已保存的主机，包括标为 **Disabled** 的未授权主机。点击主机行可编辑权限。Agent 仍只能看到已授权的主机。
- Hosts 支持批量 SSH 连接、启动片段、Agent 转发、代理、环境变量和终端编码。可通过 **Connect** 打开交互式 Telnet。Telnet 明文传输数据，请仅在可信网络使用。
- 可为密钥绑定 OpenSSH 用户证书。macOS 和 Linux 可通过支持 FIDO2 的 OpenSSH 注册触摸确认型凭据。暂不支持 PIN 注册和驻留密钥发现，真实硬件仍待验证。
- 直连主机可启用 **Mosh**，需要 UTF-8、可达的 UDP 端口、本机 `mosh-client` 和远端 `mosh-server`。使用代理或跳板时请选 SSH。

**Terust 0.2.2-beta.2 Agents 预览与终端修复 · 2026-12-18**

**请先备份 Vault。** 退出 Terust 和所有 MCP 客户端，备份整个 Vault 目录，并保留系统凭据库的访问权限。桌面端、MCP 和命令行均可能将 Vault 升级到 v30。回退到 v0.2.1 或更早版本需要恢复升级前的备份。

- **Agents** 按任务汇总多台主机上的 MCP 调用。在 **Activity** 展开任务可查看每步结果和退出码，审批浮窗在任意标签页都可使用。
- Vim 开启鼠标上报后可用滚轮滚动，退出 Vim 后恢复浏览终端历史。
- 复制终端内容时用空格替换隐藏字符。未启用括号粘贴时，含换行的内容会被整段拦截，包括末尾的回车。
- SSH 重连保留回滚历史，在新 Shell 启动前重置终端模式，不重放之前的输入。

**Terust 0.2.2-beta.1 Agents 预览版 · 2026-12-17**

**预览版，供测试使用。** 首次打开前请退出 Terust 和所有 MCP 客户端，备份整个 Vault 目录，并保留对系统凭据库的访问权限。桌面端、MCP 或命令行均可能将 Vault 升级到 v30。回退到 v0.2.1 或更早版本时，需恢复升级前的备份。

- 在 SFTP 旁打开 **Agents**，查看在线客户端、运行中的任务和需要关注的异常。在任意标签页都可以通过浮窗审批命令。
- 在 **Activity** 展开任务，查看各主机上的操作、结果和耗时。可按客户端或主机搜索，在 **Host access** 筛选连接、断开主机或撤销客户端授权。
- MCP 客户端可通过 `task_group_id` 和 `task_name` 聚合同一会话中的调用。即使关闭 Logs，任务标题也会在本机加密保存，请勿在标题中填写敏感信息。命令输出仍需手动开启日志才会保存。

**Terust 0.2.1 SSH 兼容性 · 2026-12-17**

- 服务器支持时，Terust 优先使用 ML-KEM 与 X25519 的混合密钥交换，并兼容 SNTRUP761/X25519 的两种协议名称。
- 现在可以连接要求使用 NIST ECDH、SHA-2 Diffie-Hellman 或 AES-128-GCM 的服务器。主机指纹验证、终端、SFTP、端口转发和 MCP 共用相同的 SSH 协商配置。
- 无需修改配置，Vault 格式沿用 v29。从 v0.1.6 或更早版本升级时，请先备份 Vault，并保留系统凭据库的访问权限。

**Terust 0.2.0 MCP 会话隔离与可选的本机 HTTP · 2026-12-16**

**升级前**请先完成传输和 Agent 任务，退出 Terust 和所有 MCP 客户端，备份整个 Vault 目录并保留系统凭据库的访问权限。首次通过桌面端、MCP 或命令行打开旧库会迁移到 v29。回退到 v0.1.6 或更早版本时，需恢复升级前的备份。

- **默认仍用 stdio**，已有客户端配置保持不变。即使同一客户端同时建立多个会话，各自的 SSH 连接、任务、审批和实时输出也相互隔离。
- **Settings → MCP** 支持接入 Codex、Claude Code 和 Cursor，检查配置并手动切换传输方式。确认前可核对身份和配置路径，安装后请重启对应的 Agent。
- **可选的本机 HTTP** 让多个 Agent 直接连接桌面端，省去每个 Agent 的 MCP 子进程。仅在可信电脑上点击 **Start HTTP**，使用期间保持桌面端运行。默认不监听，开启后只绑定 `127.0.0.1:47861`。为每个 Agent 使用独立令牌，不要转发端口。

**Terust 0.1.6 SFTP 断点续传与文件权限修复 · 2026-12-16**

- 桌面 SFTP 支持暂停和继续单文件上传、下载。开启 **Settings → Terminal → Autoreconnect** 后，断线时自动重连，校验已传部分后继续传输。
- 传输队列显示方向、已传大小、速度、剩余时间和重试倒计时。校验进度与传输进度分开显示。
- SFTP 上传和远程复制保留普通 Unix 权限，服务器策略可能进一步收紧权限。覆盖远端文件时保留目标原有权限、所有者和用户组，无法保留时停止替换。
- 修复 macOS 下点击 SFTP 和 Vaults 标签上半部分无响应的问题。

**Terust 0.1.5 MCP 执行结果与终端内存优化 · 2026-12-16**

**升级前**请完成传输，退出 Terust 和 MCP 客户端，备份整个 Vault 目录并保留系统凭据库的访问权限。本版会将本地数据库升级到 v27。回退到 v0.1.4 时需恢复升级前的备份。

- MCP 命令和脚本区分成功、非零退出、未执行和结果未知。即使关闭日志，Activity 也能查看退出码或错误原因。
- 断线、超时或取消后，Terust 保留已接收的输出，不自动重放命令。结果未知时请先核对远端状态。取消单个任务不影响同一 SSH 连接上的其他通道。
- 窗口缩放停止后，终端分批释放多余内存，回滚上限仍为 1 万行。

**Terust 0.1.4 SSH 重连与紧凑标签栏 · 2026-12-16**

- macOS、Windows 和 Linux 桌面端可感知网络变化。开启自动重连后，Terust 会检查 SSH 连接，必要时在原标签重连。保留历史输出，不重放输入。
- 缩小窗口时优先显示当前标签。标签较多时，点击 **…** 搜索并切换标签。悬停在同步图标上可查看状态和最近成功时间。
- Linux x86_64 新增 tar.gz 通用包，保留 Ubuntu DEB。通用包需要 glibc 2.39 及以上版本和桌面运行库，升级时请手动下载。

**Terust 0.1.3 全局 MCP 审批浮窗 · 2026-12-14**

- 在[浮窗中审批 MCP 命令](docs/mcp.md)，终端输入不中断。可切换多条请求，收起后点盾牌重新展开。更新后重启 MCP 客户端即可查看每条请求的 90 秒倒计时。
- 修复缩放窗口或打开主机编辑抽屉后主机名提前截断的问题。

**Terust 0.1.2 应用内更新与终端补全修复 · 2026-12-14**

- 旧版用户请先[手动安装 v0.1.2](https://github.com/biaogd/terust/releases/tag/v0.1.2)。安装包默认每天向 GitHub 查询最新正式版，可在 **Settings → Version** 手动检查或关闭自动检查。
- 支持查看更新说明、跳过版本、取消下载。安装前校验更新清单的 Ed25519 签名、安装包大小和 SHA-256，退出前提示正在进行的工作。
- 本地和 SSH 终端聚焦时，Tab 与 Shift+Tab 会传给 Shell。自动建议和历史导入设置保持不变。

**Terust 0.1.1 新增 Windows 和 Ubuntu 安装包 · 2026-12-14**

- [下载 v0.1.1](https://github.com/biaogd/terust/releases/tag/v0.1.1)，支持 Windows x64、Ubuntu 24.04 amd64 和 Apple Silicon Mac。安装前请[校验文件](docs/release.md#安装与校验)。
- Windows 接入 ConPTY、DPAPI 和本机 MCP 命名管道。Linux 支持 X11 和 Wayland，使用 Secret Service 保护 Vault 密钥。
- Windows 和 Linux 新用户默认使用 PC 快捷键，保留已有配置。终端中的 Ctrl+C 仍会传给 Shell。
- 发布包提供三平台的许可声明与对应依赖源码。

**Terust 0.1.0 首个预览版 · 2026-12-13**

[首个版本](https://github.com/biaogd/terust/releases/tag/v0.1.0)提供 Apple Silicon 版 DMG，采用临时签名，未经 Apple 公证。也可以按[桌面指南](docs/guide.zh-CN.md)从源码构建。

- 可以分组管理 SSH 主机，在终端和 SFTP 间切换，使用本地、远程及动态端口转发。
- 默认将数据保存在本机。个人同步需要自托管 Cloudflare Worker 和 D1，每个实例供一个人的设备配对。
- 本机 MCP 接入默认关闭。连接客户端后，按主机单独授予权限。
- 终端、设置及主机预览共用 64 套 Terust 配色。升级后旧主题名会匹配到新的相近配色，实际颜色会改变。读取时保留原来的配置，重新选择主题时保存新名称。
- 升级到 v26 前请备份 Vault。不要把本机数据库、邀请码、恢复码或 MCP 令牌放进源码仓库。
