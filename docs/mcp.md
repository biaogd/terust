[Terust](../README.zh-CN.md) · [English](mcp.en.md) · 简体中文

# Terust MCP

Terust 的本地 MCP 服务与 Desktop 共用 Vault、Keychain 和已信任主机。默认使用 stdio，v0.2.0 还支持由桌面进程提供的本机 HTTP。两种方式使用同一套工具和授权。Desktop 的标签页、当前目录和输入流保持独立。不同连接对同一台服务器的文件和服务所做的改动仍会彼此影响。

## 首次接入

1. 先把 Terust 放到固定位置。stdio 配置使用当前可执行文件的绝对路径。更换应用位置后需更新配置。
2. 在 **Settings → MCP** 选择 Agent（默认 Codex），点击 **Connect Codex**，核对文件路径并确认。首次接入会启用本机 MCP、创建客户端并写入 Codex 配置。重启 Codex 后调用 `list_hosts`，新客户端看到的列表为空。
3. 在 Desktop 保存主机和 SSH 用户名。在 **Host access** 选择主机。若本机尚未信任，点击 **Verify Host**，核对地址、端口、算法和 SHA256 指纹，确认无误后点 **Trust Host**。也可在普通 SSH 连接时选 **Add and continue**。
4. 在 Host access 选择主机，核对用户名、端点及指纹。设置权限并确认 Save Access。也可从已保存的主机编辑页选择 MCP Access → Manage。Apply to Group 会把当前设置应用到同组现有主机，覆盖其原授权。任一目标不满足条件则整批回滚。新增、移入或从其他设备同步的主机需要单独授权。
5. 自定义客户端可展开 **Manage clients**，按需开启 MCP，通过 **Add Client** 创建独立身份。内置安装支持从 **Install…** 选择目标应用，其他应用可按下文手动接入。
6. 从顶部 [Agents](#agents-任务视图) 查看客户端、连接、任务和近期记录。点击待审批任务的 **Review** 可打开对应浮窗。仍可取消任务、断开指定主机或撤销客户端。撤销后客户端配置文件中的旧令牌失效，旧条目可在对应应用中移除。

配置中包含明文客户端令牌。只把它放在自己的私有用户配置中，不要粘贴到聊天、项目文件或工单。配置安装使用临时文件合并。macOS 和 Linux 使用 0600 权限，Windows 在创建文件时就只授权当前用户。遇到无效格式、符号链接或读取后发现内容变化时会停止。安装和修复只会在用户确认后写入。默认位置见下表。

| 客户端 | 默认用户配置 |
| --- | --- |
| [Codex](https://developers.openai.com/codex/mcp/) | `~/.codex/config.toml`，支持 `CODEX_HOME` |
| [Cursor](https://cursor.com/docs/context/mcp) | `~/.cursor/mcp.json` |
| [Claude Code](https://code.claude.com/docs/en/mcp) | `~/.claude.json`，支持 `CLAUDE_CONFIG_DIR` |

默认的 stdio 由客户端启动本机子进程，不需要 TCP 监听、服务器、云账号或 Cloudflare。在客户端提供的进程环境中使用 `TERUST_MCP_TOKEN`。自定义数据目录时，生成的配置也会包含 `TERUST_DATA_DIR`。

首次验证时，可以只让 Agent 调用 `list_hosts`。授权前列表为空，授权后应只列出预期主机。测试主机打开 **Enable host access**，保存默认的 **Ask Before Changes**。请求执行 `uptime && id -un` 应直接返回，`printf hello; sleep 1` 应等待 Desktop 确认整批命令。测试完关闭开关并保存。

## 可选的本机 HTTP

适合多个 Agent 共用一台可信电脑。使用带 `initialize` 和会话 ID 的 [Streamable HTTP](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports)。每个连接仍独立管理任务和 SSH 通道。使用 v0.2.5 前请[备份 Vault](guide.zh-CN.md#安装与升级)，v0.2.2-beta.2 及更早版本无法打开迁移后的 v32 数据库。

1. 在 **Settings → MCP** 启用 MCP，点 **Start HTTP**。检查 **Local HTTP · Running**。仅监听 `http://127.0.0.1:47861/mcp`。占用时停止接入，核实占用程序，再点 **Retry**。地址固定，其他本机进程也可能在 Terust 关闭后占用它，不能仅凭 URL 识别服务。不要转发端口，多用户设备建议保留 stdio。
2. 在 **Setup transport** 选择 HTTP，通过 Agent 下拉菜单选择 Codex、Claude Code 或 Cursor。首次接入点 Connect，已有配置点 **Switch to HTTP**。确认身份和配置路径后才写入。切换保留该身份的主机权限。重启 Agent，用 `list_hosts` 验证。单独启动服务或更改下拉选项都不会写入客户端配置。
3. 其他客户端通过 **Manage clients** 单独创建身份。**Copy URL** 只复制地址。**Copy Instructions** 生成去掉令牌的模板。在私有设置中用 **Copy Token** 填充 `Authorization: Bearer <private token>`，每次请求都要携带。不要把令牌放进 URL、聊天或项目仓库。
4. HTTP 运行时需保持桌面应用开启。关闭设置窗口不影响连接。**Stop HTTP** 结束 HTTP 会话及其任务，保留 stdio。关闭 MCP 总开关会使两种会话失效并复位 HTTP 开关。恢复 stdio 时选 **Switch to stdio** 并重启客户端。

缺失或错误的凭据返回 401。主机或来源不匹配返回 403。重启、会话过期或身份不匹配时旧会话返回 404，重新初始化并核查上次任务结果。不要自动重放命令。客户端异常退出时，空闲 HTTP 会话通常约 5 分钟后回收，活动事件流可延长会话。

## 在 MCP 页面核对主机

**Connected** 表示客户端已连接本机 MCP。主机信任和客户端授权分别保存。**Verify Host** 只对选中端点执行 SSH 密钥交换，最多等待 15 秒，不发送登录凭据，不打开终端。请用服务器管理员提供的指纹等可信来源核对。

若有同步指纹，确认框会同时显示它和服务器返回的指纹。不一致时只能关闭，请先向管理员核实变更。即使两者一致，也要手动确认。确认后页面自动显示本机指纹，保留当前权限草稿。点击 **Save Access** 并确认后客户端才获得权限。组授权要求所有成员均已信任。

切回设置窗口、重新进入 MCP 或点击 **Check again** 都会重新读取主机信任状态。取消、连接失败或验证期间主机信息变化时不会写入本次信任。

## 通过跳板机访问目标

v0.2.5 首次打开旧库会升级到 Vault v32。请先备份整个 Vault，v0.2.2-beta.2 及更早版本无法打开升级后的库。

1. 在 Hosts 给目标配置跳板链，保存每一跳的 SSH 用户名和可免交互使用的凭据。先从 Hosts 连接目标，逐跳核对并保存指纹。链式目标不会从 MCP 设置页直接探测。
2. 在 **Settings → MCP → Host access** 选择目标机，核对目标和按顺序列出的跳板，选择权限并确认 **Save Access**。如刚建立信任，点 **Check again** 刷新。
3. 在 **Agents → Host access** 查看已授权的目标。只授权目标即可通过跳板连接。单独在跳板执行命令需要另行授权。若使用 **Apply to Group**，同组中的跳板也会作为独立目标获得权限。

stdio 和本机 HTTP 共用这套授权。更改路径或跳板身份后需要重新授权。跳板不可达、禁止转发或指纹不符时连接停止，不尝试直连。

## 其他 Agent 手动接入

1. 打开 **Settings → MCP → Manage clients**。在 **Manual setup** 点 **Copy Instructions**，把说明交给 Agent。即使 MCP 尚未启用，也可以复制。以下以 stdio 为例。说明含本机路径、stdio 配置模板和验证方法，令牌位置是占位符。
2. 请 Agent 将模板合并到它自己的私有用户配置中。不同应用的外层字段可能不同，启动命令使用界面显示的可执行文件路径，参数是单独的 `mcp`，传输类型是 `stdio`。如果模板包含 `TERUST_DATA_DIR`，一并保留。
3. 启用 MCP，为这个 Agent 创建或选择专属客户端。核对 **Manual setup** 标题旁的名称，点 **Copy Token** 并确认，自行在私有配置的 `TERUST_MCP_TOKEN` 中替换占位符。若客户端直接接受 `mcpServers` 格式，可改用 **Copy JSON** 复制完整配置。只有 **Copy Instructions** 适合发给 Agent。
4. 重启 Agent，调用 `list_hosts`。返回空列表表示连接成功，当前客户端尚无可见主机。按需在对应客户端的 **Host access** 中授权。复用同一令牌的 Agent 共享权限和撤销状态。

使用 `mcpServers` 的客户端可以参考以下结构。示例使用 macOS 路径。Ubuntu 安装 DEB 后可用 `/usr/bin/terust`。Windows 请将 `%LOCALAPPDATA%\Programs\Terust\bin\terust.exe` 展开为当前用户的完整路径，在 JSON 中转义反斜杠，也可以直接从 **Manual setup** 复制命令。在客户端的私有配置里替换令牌占位符，自定义数据目录时按界面说明补上 `TERUST_DATA_DIR`。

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

## 检查和修复 Codex

打开 **Settings → MCP** 或切回设置窗口时会重新检查，也可以点 **Check again**。检查只比对配置和本机令牌校验值。优先沿用配置中已绑定的身份，其次查找与 Agent 同名的客户端。重装后从同步恢复的 Vault 不包含 MCP 客户端，点击 **Repair** 即可重建本机身份并修复旧条目。

| 状态 | 含义与操作 |
| --- | --- |
| Not configured | 用户配置缺少 Terust。点击 **Connect Codex** 即可接入。复用已有身份时会提示确认。 |
| MCP disabled | 配置有效，本机服务已关闭。点击 **Enable** 恢复，已有客户端会按保存的权限重新生效。 |
| Needs repair | 程序路径、启动参数、数据目录、启用状态或令牌需要更新。点击 **Repair**，核对提示中的客户端及配置路径后确认。 |
| Configured | 配置有效，当前没有活动的 MCP 会话。修改配置后重启 Codex 再试。 |
| Connected | 该客户端当前已连接。正在运行的进程可继续使用旧配置，下一次启动时才读取新值。 |

自定义名称的客户端也可通过 **Install… → Codex** 检查和修复。修复使用当前运行的 Terust 路径，保留其他服务、额外环境变量及主机授权。遇到另一个有效客户端、同名的其他服务或无法解析的配置，先手动核对再检查。Cursor 和 Claude Code 安装仍保留已有同名条目。

## 权限和日志

**Ask Before Changes** 的审批请求会显示在 Terust 主窗口和设置窗口的右上角。浮窗不会抢走终端焦点，按 Enter 仍然发送给当前终端。核对客户端、主机、SSH 用户和完整命令或文件操作后，点击 **Allow Once** 单次放行或 **Deny** 拒绝。长命令可以滚动查看。

浮窗在原文上方说明审批原因。红色标出可能修改文件、权限或服务的操作、切换用户和需要检查的输出重定向。琥珀色标出未授权的工具查询、脚本或无法确认只读的部分。例如 `uptime; systemctl restart web; pwd` 会突出显示中间的服务操作。即使条件可能跳过某条命令，也会检查该分支。语法无法解析或超过分析上限时，请核对整段请求。

高亮只帮助定位，**Allow Once** 批准的是完整原文。逐条审批、共享脚本、远端文件修改和本机文件上传会各自说明原因。风险高亮在本机生成。默认不调用外部模型。旧版 MCP 进程缺少标注时仍可核对原文。

拖动标题可以移动浮窗。用左右箭头切换请求。点 × 只收起浮窗，点顶栏的盾牌数字重新打开。各窗口共享审批结果，每条请求独立倒计时，收起或切换不会暂停 90 秒期限。旧版 MCP 进程可能不显示倒计时，重启对应客户端后即可使用新版进程。

### macOS 后台审批提醒

在 Terust.app 的 **Settings → MCP** 勾选 **Notify me of pending approvals**，首次开启时允许 macOS 发送通知。这个开关默认关闭，只保存在本机。若系统已拒绝通知，请在 **系统设置 → 通知 → Terust** 打开通知并选择横幅或提醒，然后回到 MCP 设置。声音和专注模式遵循系统设置。

当 Terust 位于后台、隐藏或窗口全部最小化时，每条新审批提醒一次。标题显示客户端名称，例如 **Codex · Approval required**。正文显示操作和任务名，例如 **Upload file · 部署 web-service**。没有任务名时显示任务编号。点击通知会打开对应的审批卡片，请在应用内核对后决定。关闭通知不会拒绝请求。处理、取消或超时后，Terust 会移除对应的提醒。前台仍使用窗口内浮窗。

客户端名称和任务名可能出现在锁屏上。请使用不含敏感信息的名称。Terust 不会从命令、主机地址、文件路径或输出中提取标题。

### 主机权限档位

- 主机改名或更换终端主题时继续运行原任务。更新密码或托管私钥后，旧连接和任务失效，后续连接使用新凭据。继承的实际 SSH 端口变化时移除原授权，改回旧端口也需要重新授权。
- 新活动摘要会加密保存任务使用的主机名称。即使主机后来被改名或删除，历史名称仍可查看。旧记录缺少可验证的名称时显示 Unknown。关闭日志时仍不保存命令和输出。

| 主机模式 | 可以执行的操作 |
| --- | --- |
| Read Only | 内置巡检和授权目录读取。其他命令返回 `read_only`，不弹审批。禁止脚本、交互会话、SFTP 写入和日志标注 |
| Ask Before Changes | 新启用主机的默认选项。内置巡检和授权目录读取直接放行。可选用 Jev 复核额外的只读查询。其余命令、共享脚本和 SFTP 写入逐次确认 |
| Full Access | 可执行任意 SSH 命令及启动独立交互式 shell，无需逐条审批 |

关闭 **Enable host access** 并保存会撤销该客户端对主机的访问。升级后重启 stdio 客户端，避免旧进程继续使用旧规则。Vault 沿用 v32。旧版逐条审批和仅脚本授权分别保留为 **Ask Before Changes → Advanced options** 中的两种互斥限制。**Require approval for every command** 连内置巡检也需审批。**Allow only shared snippets** 禁止所有普通命令，已勾选的脚本可以直接执行。共享脚本可被读取，正文变化后须重新授权。两种限制下，SFTP 写入均需审批。

**SFTP access** 和本客户端的日志读取默认关闭。开启 SFTP 需填写绝对远程目录，写入、上传、重命名跟随主权限。旧授权若仅允许 SFTP 读取，保存时保留该上限。要跟随主权限，关闭再打开 SFTP 并核对保存摘要。本机文件上传始终逐文件确认一次。

### Jev 只读复核

在 **Settings → MCP → AI Command Review** 输入 TypeSafe API 密钥，点击 **Enable Jev**。此选项默认关闭，启用后立即影响本机所有使用普通 **Ask Before Changes** 的客户端和主机。密钥通过本机 Vault 密钥加密保存。点击 **Disable and forget key** 可关闭复核并移除已保存的密钥。

1. Terust 先在本机检查整批命令。内置规则已放行的请求直接执行。明确修改、提权、任意脚本、未授权工具、目录越界或无法安全重建的请求直接交给你审批。
2. 对剩下的[受限查询](../crates/automation/src/readonly/shell/fallback.rs)，Terust 把尚未确认的步骤合并成一次请求，发给 TypeSafe 的 `jev-latest`。模板保留校验过的选项、采样间隔、次数、行数、输出列和相邻待复核步骤之间的管道。例如 `ps -C nginx -o pid,comm | head --lines 3` 会变为 `ps -C PROCESS -o pid,comm | head --lines 3`。路径、搜索词、主机、端口、进程名和 PID、服务名、容器名及输出不会发送。
3. [Choice](https://docs.typesafe.ai/primitives/choice) 返回 `read_only` 且 `confidence > 0.90` 时才自动执行本机重建的计划。恰好 0.90、模型建议复核、2 秒超时、密钥错误或响应异常都会显示原因，整批原文只需审批一次。审批前不会执行任何步骤。

每批最多向 Jev 提交 16 个诊断模板。相邻的 Shell 管道步骤即使显示在同一行，也分别计入上限。可复核的范围包括以下几类。

- **系统巡检**支持 `vmstat 1 5`、`iostat -xz 1 3` 和 `mpstat -P ALL 2 3` 等有界采样，间隔 1 至 5 秒，次数 1 至 6 次。还可复核 `lsof -i :443`、`nginx -v`、`journalctl -u nginx --utc -n 50` 等查询。端口查询强制使用数字地址和端口。
- **授权文件**支持 `wc -l app.log`、`grep -ic ERROR app.log`、`grep -v DEBUG app.log | tail --lines 20` 和 `head -20 app.log | sort | uniq -c`。本机只对已授权的文件做简单文本匹配和受限过滤。路径、搜索词和文件内容留在本机与主机之间。
- **已授权工具**支持 `git log -1 --oneline`、`docker container ls -a` 和 `kubectl get pods --output=wide` 等等价写法。仓库、容器日志和集群范围仍受原授权限制。Jev 不能批准未授权工具、任意脚本或 HTTP 请求。

可选的 5 分钟缓存默认关闭。开启后，只在同一个 MCP 会话、同一主机授权和相同设置下，复用完全相同命令的只读放行结果。缓存只保存在内存里，本机检查每次照常执行。Jev 不改变 **Read Only**、强制逐条审批、仅共享脚本或 **Full Access**，也不处理文件写入或本机上传授权。

### 内置巡检范围

两个受限档位共用严格的 Unix 命令和参数规则。示例按类别列出，完整规则见 [readonly.rs](../crates/automation/src/readonly.rs)。

| 场景 | 免审批示例 |
| --- | --- |
| 主机、用户和时间 | `uptime`、`uname -a`、`hostname -I`、`whoami`、`id`、`date -u`、`cat /etc/os-release` |
| CPU、内存和进程 | `lscpu`、`nproc`、`free -h`、`vmstat`、`top -bn1`、`ps aux --sort=-%mem \| head -10` |
| 文件系统和磁盘 | `df -h /`、`lsblk -f`、`ls -lah /var/log`、`du -sh /var/log`、`iostat` |
| 网络状态 | `ip -br addr`、`ip route`、`ss -tulnp`、`netstat -an` |
| 服务和日志 | `systemctl status nginx`、`systemctl --failed`、`journalctl -u nginx -n 50`、`dmesg` |
| 文件信息和校验 | `test -f /etc/hosts`、`stat -c '%n %s' /etc/hosts`、`file /etc/hosts`、`readlink -f /etc/os-release`、`sha256sum /etc/hosts`、`md5sum /etc/hosts` |
| 输出和过滤 | `echo '--- status ---'`、`printf '%s\n' ready`、`ps aux \| grep -Ei 'nginx\|java' \| wc -l`、`cat /etc/hosts \| cut -d ' ' -f1 \| sort \| uniq -c` |

一次 `exec` 可以提交一整批巡检。以下示例只产生一个任务，共用超时、输出和 Shell 退出码。

```sh
set -e
uname -m; pwd; id -un
systemctl show web-service -p ActiveState -p MainPID
if systemctl is-active --quiet web-service; then
    journalctl -u web-service --since "10 minutes ago" -n 100 | grep -Ei 'warn|error' || true
fi
```

Terust 会先解析整批，检查每个子命令、参数和所有分支，包括短路时可能跳过的部分。只要一处涉及修改或无法确认只读，**Read Only** 就拒绝整批，**Ask Before Changes** 则对完整原文请求一次审批。审批前不会执行前面的查询。获准执行后遵循 Shell 的顺序和退出规则，失败不会回滚已执行的操作。

- 支持换行、分号、`&&`、`||`、分组、注释、静态引号、简单 `if/elif/else`、`test`、单项 `[ -f … ]` 等判断，以及 `set -e`、`set -u`、`set -eu`。只自动接受固定的 `2>&1` 和标准输出、错误输出到 `/dev/null`。
- 每批最多 8192 字节，自动执行最多 64 个简单命令，每条含命令名最多 32 个词，每条管道最多接四段受限过滤。支持 `grep`、`head`、`tail`、`wc`、`cut`、`sort`、`uniq`、`tr` 和校验和工具。超出解析预算或嵌套限制的命令需要审批或被拒绝。
- 支持顶层静态赋值、固定列表的 `for`（嵌套合计最多 32 次）、字面量或通配兜底的 `case` 和有限的 `[[ … ]]`。例如 `for svc in nginx redis; do systemctl is-active "$svc"; done`。所有分支都会检查。任意命令替换、动态循环、函数及未知选项仍需审批或被拒绝。
- `systemctl show` 需指定允许的属性，例如 `-p ActiveState -p MainPID`。允许用它或 `pgrep` 查询单个 PID，再传给 `ps -p`。例如 `P=$(systemctl show nginx -p MainPID --value); ps -p "$P" -o pid,comm,etime`。查询失败、空值、零、多行或非正整数会中止整批并返回 125。
- 文本过滤限完整匹配的模板，例如 `sed -n '1,100p'`、`awk 'NR<=10'` 和 `awk '{print $1,$2}'`。不能追加其他语句。

#### 授权目录和可选查询

开启 SFTP 后，一次 `exec` 可以按顺序执行 Shell 巡检和[授权目录查询](../crates/automation/src/files/inspect.rs)。例如授权目录为 `/srv/app` 时，以下命令可由本地规则放行。

```sh
set -e
uname -a
cd /srv/app
ls -lah
if test -f app.log; then tail -n 20 app.log; fi
df -h
```

混合查询支持换行、分号、`&&`、`||`、简单 `if/else` 和开头的 `set -e`。各步共用任务、输出上限和超时。Shell 巡检各自通过独立的 SSH exec 通道执行，文件参数仍限于[内置系统路径](../crates/automation/src/readonly.rs)。应用文件通过 SFTP 读取，工作目录默认为授权根目录，首次目录操作可以用 `cd` 切换一次。`cd` 只影响虚拟目录，文件内容不会传给远端 Shell。列表和元数据使用简化格式。支持文件判断、`find . -maxdepth 2 -type f -name '*.log'`、读取和校验。拒绝上级路径和越界读取，不跟随符号链接。文本文件最多 512 KiB，校验和按流计算。遍历最多 8 层、500 个条目。SFTP 读取失败会停止整批，不会改用 Shell 重试。

例如 `uptime; grep -c ERROR app.log; vmstat 1 3` 需要 Jev 一次复核两个模板。未启用 Jev 或复核不通过时，普通 **Ask Before Changes** 会在执行第一步前请求整批审批。**Read Only** 仍只执行本地规则完整识别的批次。

在 **Settings → MCP → Host access → Advanced options** 中按客户端和主机授权。[可选查询](../crates/automation/src/readonly/tools.rs)默认关闭，旧授权保持原状。Agent 可从 `get_host` 的 `queries` 查看范围。

- Docker 固定本机 `/var/run/docker.sock`，支持 `ps`、`images`、`stats --no-stream`、`info`、`version` 和少量容器状态字段。容器日志需另行开启并指定 `--tail`。
- Git 需要开启 SFTP。仅选择 SSH 与 SFTP 路径相同、配置可信的仓库根目录。支持 `status`、`log -n 10`、`branch --show-current`、`rev-parse HEAD`、`diff --stat` 和 `show --stat` 等固定形式。拒绝外部过滤器、配置包含和未识别的仓库配置。
- Kubernetes 使用远端受信任的 `/etc/terust/kubeconfig`，固定 context 与 namespace。请配置仅有相应读取权限的凭据。允许 `get pods`、`get services` 和 `get deployments`。Pod 日志需单独开启并指定 `--tail`。Secrets、跨命名空间、远端执行和修改操作均不自动通过。

通过检查后仅执行重建的命令，外部工具使用清空后的环境和系统路径。工具缺失时不会退回原命令。此机制依赖可信的远端登录 Shell、`/usr/bin/env` 和系统工具。进程参数和日志可能含敏感信息。严格只读请配合服务器端低权限账号。

- Full Access 具有远端 SSH 用户的权限。限制 SFTP 工具无法限制通过 shell 访问的路径。高权限场景建议使用低权限远程账户和服务端隔离。SFTP 目录校验会拒绝越界、上级目录和可见的符号链接。远端文件系统可并发改变，客户端路径校验无法提供服务端沙箱的隔离保证。
- 每个 MCP 会话单独管理任务，最多保留 32 个任务，每台主机最多同时运行 4 个。空闲连接约 5 分钟后回收。普通命令默认 30 秒，持久会话默认 1 小时。单次审批最多等待 90 秒。会话终止、撤权、超时或取消会关闭相应通道，已经在远端脱离会话的进程可能继续运行。
- **Agents → Activity** 展示实时调用和最近 100 条审计。展开任务后点击操作行查看操作、记录时间、本地客户端、主机、结果和耗时。超时和取消后，远端进程仍有可能继续运行。用返回箭头或 Esc 返回列表。
- 开启 **Settings → Logs → Personal** 后，新任务结束时将命令、脚本和终端输出加密保存在本机。记录包含执行时的目标，有退出码时显示退出码。超时任务可能只有部分输出。交互式输入仅记录终端回显，SFTP 文件正文不进入日志。未记录、已删除或已过期的内容无法恢复。
- MCP 按任务结束顺序跨主机和客户端保留最近 100 条有内容的日志。更早的书签在 **Vaults → Logs** 中保留，取消这些书签会清理相应旧日志。普通终端的保留规则不变。删除日志会移除关联内容，保留审计摘要。日志和授权均不参与个人同步。
- 允许读取日志时，只能访问当前客户端在该主机授权下的 MCP 记录。其他客户端和 Desktop 的日志不对它开放。授权给 Agent 的命令结果会返回到调用方，可能由该客户端发给它使用的模型服务。远程输出、脚本和文件都应作为不可信数据处理。

## Agents 任务视图

v0.2.2 在 SFTP 旁新增 **Agents**。更新后重启 stdio 客户端，让它加载新的工具参数。下图使用模拟的 MCP 会话和任务。

![Agents 总览中，Codex 正在检查两台 API 主机，Claude Code 正在跑集成测试](screenshots/agents.jpg)

- **Overview** 的 **Running now** 显示当前执行或待审批的调用。极短调用可能在两次刷新间完成，可在 **Activity** 查看。**Needs attention** 展示最近三组异常，点 **Review** 查看其余记录。
- **Host access** 按客户端列出本机保存的全部主机，**All hosts** 也包含标为 **Disabled** 的未授权主机。点击主机行可在 MCP 设置中编辑该客户端对这台主机的权限。点击已授权主机旁的 **Activity** 查看历史。这里还可以断开连接或撤销客户端。Agent 调用 `list_hosts` 仍只能看到自己已获授权的主机。
- 同一 MCP 会话内，给相关操作传相同的 `task_group_id`，如 `release-84`。用 `task_name` 指定简短标题，如“发布订单服务”。两个字段均可选，最多各 128 个字符。标题随本机审计加密保存，即使 Logs 关闭也会保留。不要填写密码、命令或输出。
- 支持这些参数的工具包括 `list_hosts`、`exec`、`run_snippet`、`open_session` 和 SFTP 文件工具。可以在 `list_hosts` 时命名，在后续操作中复用分组 ID。缺少显式 ID 时，若收到 Codex 对话和轮次标识，则按该轮分组。仅同名、同主机或同一会话的操作保持独立。
- 所有已知调用结束后，该组退出 **Running now**。**Calls complete** 只说明当前记录里的调用已完成，无法确认整个业务目标已实现。相同标识的新调用会重新进入该组。查询和取消单次执行仍用原来的数字 `task_id`。批量取消只请求取消确认时列出的操作，无法阻止后续调用或保证远端进程已退出。
- 同一任务、主机和授权下，失败结束后重新执行相同命令、脚本或同一目标的文件操作并成功，先前的失败不再影响任务汇总。**Activity** 保留每次尝试的结果。其他目标的成功、并发调用和普通检查不会消除该失败。超时、结果未知、拒绝和审批过期仍需关注。旧记录没有目标标识时，仅在该主机授权下恰有两次上传，且先报 `local_file_unavailable`、后上传成功时推断为重试。

在 **Activity** 中展开 **Check background workers**，可以看到同一条检查命令在 `api-east` 成功，在 `api-west` 返回 **Exit 3**。点击操作行可查看详情。图中的历史命令以已开启 **Settings → Logs → Personal** 为例，事后开启日志无法还原旧命令。

![跨主机任务的三次操作和退出码，按主机展开显示](screenshots/activity.jpg)

## 工具

使用 [MCP 官方 Rust SDK](https://github.com/modelcontextprotocol/rust-sdk) ，支持 stdio 和本机 Streamable HTTP。stdio 的 stdout 仅承载协议消息。工具返回结构化结果，并附兼容文本。主机、脚本、任务和日志 ID 均为整数。

| 场景 | 工具 |
| --- | --- |
| 资产 | `list_hosts`、`get_host`、`list_groups`、`list_tags`、`get_connection_status` |
| 命令与任务 | `exec`、`list_tasks`、`get_task`、`cancel_task`、`disconnect` |
| 脚本 | `list_snippets`、`get_snippet`、`run_snippet` |
| 交互会话 | `open_session`、`session_write`、`session_read`、`close_session` |
| 文件 | `list_directory`、`file_stat`、`read_file`、`download_file`、`write_file`、`upload_file`、`rename_file` |
| 日志 | `list_logs`、`get_log`、`bookmark_log`、`comment_log` |

`list_hosts` 支持 query、group、tag 筛选。普通命令和脚本可以设置 `background: true`，通过 `task_id` 查询结果。普通执行分开返回 stdout、stderr 和退出码，每个输出流最多保留 256 KiB，超出时标注 truncated。持久会话返回最近 256 KiB，读取时传上次返回的字节 cursor。文件使用绝对远程路径。内联读写上限 512 KiB，目录最多列出 500 项。

- `list_directory` 按 SFTP 服务端的批次读取，跳过 `.` 和 `..`。收到包含第 501 项的批次后关闭目录，返回前 500 项和 `truncated: true`。恰好 500 项时返回 `truncated: false`。
- `list_logs` 按任务结束时写入日志的顺序从新到旧返回，每页最多 100 条。第一次只传 `host_id`，后续将返回的 `next_cursor` 作为同一主机的 `cursor`，直到 `next_cursor` 为 `null`。仍在当前授权下保留的书签可以翻页查找，也可以用 `log_id` 直接读取或编辑。撤销主机授权后再授权，旧授权下的日志不会转给新授权。

### 一次上传一个本机文件

给目标主机授予 SFTP 写权限，在运行 Terust 的电脑上打开桌面端。每个文件只调用一次 `upload_file`。以下示例中的 `host_id` 来自 `list_hosts`，`path` 是授权目录内的完整远程文件名。

```json
{"host_id":3,"local_path":"/Users/example/build/app.zip","path":"/srv/releases/app.zip","background":true}
```

在 Terust 核对本机路径、目标主机、远程路径和覆盖选项，点击 **Allow Once**。即使是 Full Access 也要逐文件确认。90 秒内未确认则请求失效。仅支持本机普通文件，不能通过符号链接读取。覆盖已有文件需明确传入 `overwrite: true`。

Terust 内部流式上传，默认传输超时一小时，可用 `timeout` 指定秒数。后台调用返回 `task_id`，用 `get_task` 查询到 `finished: true`，成功时 `written` 为总字节数。不要重复调用上传或自行拆分文件。连接中断时先检查任务和远程文件。已有内联数据时可改传 `base64`，与 `local_path` 二选一，解码后最多 512 KiB。升级后重连 MCP 客户端以刷新工具参数。

### 判断命令结果

每次启动 stdio 或初始化 HTTP 连接都会建立独立的 MCP 会话。即使用同一个令牌，两个会话也不能互相查询任务、读写 Shell、取消任务或断开对方的连接。令牌对应的主机权限、已授权历史日志和撤销状态仍由同一客户端共享。

请原样使用返回的整数 `task_id`，不要从 1 开始枚举。编号可能跳跃。跨会话或过期的编号返回 `task_unavailable`。重启后请丢弃旧编号，先检查远端状态再决定是否重新执行。MCP 总开关关闭后，旧会话失效，重新启用时需要重新连接。

`exec` 和 `run_snippet` 创建任务后，`status` 表示任务进度，终态的 `outcome` 表示命令结果。后台执行时用 `list_tasks` 看摘要，用 `get_task` 读取输出。运行中的任务没有最终结果。参数或权限检查在创建任务前拒绝请求时，仍直接返回错误。

| outcome | 含义 | 处理方式 |
| --- | --- | --- |
| `success` | 收到退出码 0 | 根据输出核对实际结果 |
| `nonzero_exit` | 收到非零退出码 | 按命令语义检查 `exit_code` 和两个输出流 |
| `not_executed` | 命令未发送或 SSH 明确拒绝 | 查看 `error`，尊重审批决定 |
| `unknown` | 命令可能已发出，未能确认最终结果 | 先核对远端状态，避免重复执行 |

例如 `exit 7` 的结果包含 `{"status":"completed","outcome":"nonzero_exit","exit_code":7}`。兼容原有客户端，非零退出仍正常返回输出。即使工具调用未报错，也应检查 `outcome` 和退出码。命令发出后等待超时则可能收到 `{"status":"failed","outcome":"unknown","error":"timed_out"}`。

Activity 在关闭 Logs 时仍保留结果、退出码或错误原因。命令和输出继续遵循个人日志设置。旧版记录保留原始状态，没有退出码时不推断补齐。

### 断线、超时与取消

Terust 不自动重放 MCP 命令。发送前连接失败、审批期间取消或 SSH 明确拒绝请求时，结果为 `not_executed`。一旦命令可能已经发出，断线、超时或取消且无法确认退出码时，结果为 `unknown`，并附带 `retry_safe: false`。此时先检查远端实际状态。没有这个字段也不代表允许重试。

用 `cancel_task` 取消任务，或用 `close_session` 关闭交互会话。两者都返回请求处理情况和当时的任务摘要。下面的响应表示任务 12 已收到取消请求，仍在运行。

```json
{
  "cancelled": true,
  "cancellation": "requested",
  "task": {
    "task_id": 12, "host_id": 3, "operation": "exec", "status": "running",
    "cancel_requested": true, "finished": false, "duration_ms": 326
  }
}
```

| cancellation | 含义 |
| --- | --- |
| `requested` | 本次请求已受理，兼容字段 `cancelled` 为 true |
| `already_requested` | 已受理过取消请求，无需重复发送 |
| `finishing` | 结果已确定，正在写入审计记录 |
| `already_finished` | 任务已经结束，原结果不变 |

若 `task.finished` 为 false，用原 `task_id` 查询 `get_task`，直到 `finished` 为 true。这个标记只表示本地任务结束。关闭 SSH 通道后，远端进程仍可能继续运行。已接收的 stdout 和 stderr 在任务保留期间可查。如果已收到退出码，收取剩余输出时才超时或取消，保留退出码并标记 `truncated: true`。

## 命令行

同一可执行文件提供以下 CLI 命令。每次调用独立启动，使用相同的客户端环境变量和权限。不要把令牌写进 Shell 历史。请替换实际应用路径、主机和脚本 ID。最后两条命令会在远端执行，请先核对目标和脚本内容。

```sh
app="/Applications/Terust.app/Contents/MacOS/Terust"
"$app" hosts list
"$app" exec 12 "df -h"
"$app" snippet run 12 3
```

## 常见错误

- `approval_required` 表示未连接 Desktop 审批通道，打开 Terust 后再试。拒绝返回 `approval_denied`。
- `authentication_required` 表示需要交互认证。先在 Desktop 检查已保存的认证方式。只允许交互认证的主机无法无人值守连接。
- `host_key_changed` 表示实际 SSH 指纹与授权不符。请通过可靠渠道核实后在 Desktop 处理，重新授权。
- `host_not_authorized`、`snippet_not_authorized` 表示目标不在当前授权内，或配置已变化。
- `timed_out`、`cancelled` 等操作失败通过工具错误返回。远程命令非零退出也会保留退出码与两个输出流。


[桌面使用指南](guide.zh-CN.md) · [安全说明](../SECURITY.md#安全说明)
