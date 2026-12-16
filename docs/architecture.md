# Terust 的 crate 边界

桌面应用负责组装依赖。它在启动时打开 Vault，持有 Tokio runtime，把执行器和主机指纹存储传给 SSH 客户端。一个终端标签拥有一个会话和一个 VT 屏幕。SSH 会话持有其连接的引用，最后一个引用释放时关闭连接。

## 编译依赖

表中仅列出直接依赖的仓库内成员。根清单统一声明共享版本，成员清单声明自己实际使用的依赖和 feature。

| Cargo 包 | 直接依赖的内部包 | 拥有的数据与职责 |
| --- | --- | --- |
| `terust`，位于 `apps/desktop` | 下列工作区库 | GPUI 窗口、Hosts 表单与列表、标签页、认证交互、键盘焦点、IME 和绘制 |
| `terust-mcp` | `automation`、`vault` | 本机 stdio、工具参数校验、命令行适配与客户端配置合并 |
| `terust-automation` | `model`、`session`、`ssh`、`terminal`、`vault` | 客户端独立 SSH 连接、授权、任务、持久会话和本机控制通道 |
| `terust-sync` | `vault` | 设备身份、配对、签名、快照与增量加解密、冲突合并、HTTPS 请求 |
| `terust-model` | 无 | 区分已保存的 `Host`、可编辑的 `HostProfile`、可拨号的 `SshTarget`，定义 `KnownHosts` 契约 |
| `terust-import` | `model` | 校验主机 CSV 和 OpenSSH known_hosts 文件，生成主机预览或按端点去重的 SHA256 指纹，由桌面提交给 Vault |
| `terust-platform` | 无 | 用户数据目录、同步邀请位置、桌面独占锁、设备密钥的保存和读取 |
| `terust-vault` | `model`、`platform` | SQLite schema、主机记录、由地址与端口共同标识的信任记录 |
| `terust-session` | 无 | 前端 `Session` 与后端端点、输入命令、输出事件、认证应答和退出原因 |
| `terust-pty` | `session` | 启动登录 shell，管理 PTY、阻塞读写、窗口尺寸和子进程回收 |
| `terust-ssh` | `model`、`session` | 建立网络连接、校验服务器身份、用户认证、交互式 SSH channel |
| `terust-terminal` | 无 | VT 字节流解析、网格、回滚、选择、光标、键盘模式和粘贴编码 |

SQLite 是 `KnownHosts` 的一个实现。SSH 只持有 `Arc<dyn KnownHosts>`，查询和首次写入指纹都通过这个接口。以后接入另一种 Vault，协议层可以直接复用。终端库只消费字节，因此同一段录制的输出可以在没有窗口、网络和子进程的测试中重放。

Known Hosts 以地址和端口共同标识端点，列表按 SQLite 行号倒序读取。导入时使用与 SSH 连接相同的公钥指纹算法。Vault 在事务内只插入新端点，保留已有信任。批量移除会核对确认时的地址、端口和指纹，任一项变化即回滚。Convert to Host 复用批量主机写入事务，不复制凭据或移除原指纹。

## MCP 进程

Settings 在打开面板、窗口重新激活或手动复查时读取 Codex 配置。Vault 通过令牌摘要识别客户端，检查无需解锁钥匙串。配置修复须由用户确认，写入前复核客户端、权限开关及原文件，临时文件采用 0600 权限。是否在线由本机 IPC 报告单独决定。

Connect Codex 优先复用已绑定的客户端，未绑定时复用唯一同名身份或新建无授权的客户端。首次启用和创建客户端放在同一 Vault 事务中，配置写入失败会回滚。关闭 MCP 后仍可识别配置归属，连接认证始终要求 MCP 已启用。

`Terust mcp` 在启动 GPUI 前分流，只加载同一份本机 Vault 和 Tokio。每个进程单独管理 SSH 连接、任务和会话，使用已保存的用户及认证方式，连接验证器只接受授权时的指纹。普通命令走独立 SSH exec channel，分流标准输出和错误输出。持久会话通过独立 PTY 及既有 Session 协议工作。控制面板在 macOS 和 Linux 上用 Unix 域套接字，在 Windows 上用拒绝远程连接且仅允许当前用户访问的命名管道。双方用设备密钥完成双向认证后传递状态和一次性决定，关闭面板或退出 Desktop 不会释放其他进程持有的 SSH 连接。

Vault v23 增加本机开关、客户端、授权及审计表。凭据和控制密钥按用途分别封存，授权绑定客户端、目标和已核实指纹。组授权在同一事务内逐个复核已显示的目标。脚本按内容摘要授权。MCP 在任务完成时将可选加密输出和审计引用一并写入，清空或切换日志开关会使旧任务的日志代次失效。Activity 以审计 ID 定位详情，打开时才核对关联并解密。MCP 按任务结束时写入的日志 ID 保留最近 100 条有内容的记录和更早的书签，其他终端继续按目标清理。删除日志后保留摘要，关联 ID 置空。这些表没有同步映射。[安全边界和测试](mcp.md)

## 个人同步

Vault v20 另外保存设备本地的桌面偏好和可选的连接事件。它们不进入同步快照。`preferences.rs` 维护进程内共享状态，`workspace/settings` 负责独立设置窗口。字体与配色继续使用原有 `terminal_settings` 表。新会话把选择的终端模拟类型传给本地 PTY 环境变量和 SSH 的 PTY 请求。

Vault v19 保留原 ID 和本机凭据密文，新增本机与同步 ID 的映射、待确认指纹和加密的设备状态。`apps/desktop/src/sync.rs` 把所有窗口的同步请求交给进程内同一个协调器。网络访问在后台执行，不持有 SQLite 锁。Worker 与 D1 单独部署在 `sync-server/cloudflare`，服务器校验设备授权和提交版本，客户端在本机合并并重新封存敏感字段。[部署及协议边界](sync-design.md)

## 平台与本地密钥

桌面和独立启动的 MCP 客户端都通过 [platform](../crates/platform/src/paths.rs) 找到同一个 `vault.sqlite3`。只有桌面持有独占锁。设置非空 `TERUST_DATA_DIR` 可指定其他数据目录，此时不自动读取个人同步邀请。

| 系统 | 默认数据目录 | 设备密钥 |
| --- | --- | --- |
| macOS | `~/Library/Application Support/Terust` | 沿用 Keychain 的 `dev.terust.vault-encryption` 服务和原账户名 |
| Linux | `$XDG_DATA_HOME/terust`，变量为空或相对路径时使用 `~/.local/share/terust` | 通过加密 D-Bus 会话访问 Secret Service，需要已解锁的默认集合 |
| Windows | `%LOCALAPPDATA%\Terust` | 当前用户范围的 DPAPI，使用服务名和随机账户名作为附加熵 |

Vault 使用 v27 表结构和 AES-256-GCM 记录格式。`vault_key.account` 是本机专用引用。macOS 和 Linux 使用随机账户名，Windows 使用 `dpapi:v1:<账户>:<封装后的密钥>`。引用不进入同步快照。设备间迁移用同步配对，每台设备分别保护自己的密钥。单独复制数据库无法保证解密。

系统密钥不可用或已有密文丢失引用时，写入失败并保留原数据。Linux 用户需先解锁桌面密钥环。没有明文或临时密钥回退。内存测试库使用独立的临时密钥。

## 从主机卡片到屏幕

1. `hosts/editor.rs` 把表单转换成 `HostProfile`。Vault 创建记录并分配 `HostId`，编辑已有记录时按该 ID 更新。用户名、认证方式或标签改变后，服务器指纹仍归属于原地址与端口。
2. `HostsPage` 在双击时发出 `OpenSession::Ssh`。工作区订阅该事件，调用 `SshClient::open`，为会话创建 GPUI 实体。标签使用实体 ID 标识，同一主机可以同时打开多个会话。
3. `ssh/auth.rs` 在用户认证前验证服务器指纹。首次连接或指纹变化时，用一次性应答通道请求确认，等待期间 Vault 已释放锁。单次接受只适用于当前连接。持久化时首次信任和换钥都检查 Vault 仍符合用户看到的指纹状态。服务器提供 keyboard-interactive 时，SSH 自动应答无字段轮次，将有字段的挑战与回显规则交给桌面。服务器在公钥通过后声明部分成功并要求 keyboard-interactive 时，客户端继续完成第二因素。应答按字段顺序返回，仅用于当前认证。
4. `SshClient::connect` 完成认证后返回 `SshConnection`。连接可以分别开多个 channel，每个 Shell 等到远端确认 PTY 和 Shell 两个请求后发出 `Connected`。桌面通过 `open_interactive` 为每个 SSH 终端建立独立连接并取得探测句柄。数据、输入和尺寸变化沿同一会话传输。拒绝认证、正常退出码和连接关闭在界面上各有对应状态。
5. 桌面终端按批次取输出，调用 `Screen::feed` 更新网格，把设备状态查询等 VT 应答发回原会话。`terminal/canvas.rs` 将可见单元格映射到像素，`terminal/input.rs` 接入 macOS 文本输入与剪贴板。切换标签保留会话，关闭标签释放句柄并通知后端。
6. 桌面进程共用一个[系统网络监听器](../crates/platform/src/network.rs)。macOS 用 Network.framework，Windows 用 IP Helper 路由通知，Linux 订阅路由、地址和链路的 netlink 事件。每个[交互终端](../apps/desktop/src/terminal/network.rs)按 SSH 对端地址检查本机路由。网络变化时通过原连接发送 SSH 全局请求，等待最多 3 秒，不向 Shell 写入探测命令。离线时保留屏幕、暂停输入，已断开的会话等待路由恢复。
7. 交互 SSH 每 5 秒探测静默连接，连续三次无应答后在下一周期判定超时。写入持续阻塞也有 20 秒上限。SFTP、转发和 MCP 的共享连接仍按 30 秒间隔探测。已建立的终端意外断开或超时时，工作区按 Autoreconnect 在原标签尝试一次重连，从 Vault 重新读取凭据、核对目标和指纹。只继承屏幕，不继承输入队列。失败后可编辑主机或手动 `Start over`。保存口令和移除指纹仍核对原目标。

本地终端从第 2 步走 PTY 分支，之后复用相同的命令、事件、屏幕模型和绘制路径。输出队列有界，桌面每次更新按字节数和事件数让出调度机会。SSH 同时推进读写，避免粘贴等待发送窗口时阻塞远端回显。输入队列最多保留 8 MiB 和 4096 个块，整次输入预留空间后才按 64 KiB 分块入队。只保留最后一次尺寸变更。队列满时桌面提示重试，MCP 会话返回 `session_busy`。

窗口列数变化时立即重排网格并按原流程通知会话。尺寸稳定 300 毫秒后，[桌面终端](../apps/desktop/src/terminal/mod.rs)分批调用[网格回收](../crates/terminal/src/scrollback.rs)，每批约 1 MiB 单元格且最多 512 行，批次间隔 8 毫秒。只缩减行缓冲区的多余容量，最多预留 8 列给小幅调整。再次调整尺寸会取消旧任务。备用屏幕显示期间暂停，回到主屏幕后继续。回收不触发重绘或额外的 PTY 尺寸事件。

Vault v25 使用事务内变更计数分别追踪同步记录与 MCP 权限。同步快照批量读取标签和脚本目标，每次快照按需解锁一次。桌面进程在清理遗留日志前持有该 Vault 的独占锁。同一进程的多个窗口和独立 MCP 客户端可以继续共用数据库。

Vault v26 增加本地表 `recent_connections`，按已保存 SSH 主机成功建立会话的顺序保存最近 50 个主机 ID 和 Ubuntu 图标标记。删除主机会级联清除对应记录。这张表不参与同步，不依赖会话日志，升级时为空。New Tab 在工作区内单独记录标签位置和滚动状态。用户选择连接时才读取登录快照并校验主机版本。

Vault v27 在本机 `mcp_audit` 增加可空的 `exit_code` 和 `error`。新命令和脚本的 `outcome` 与 [MCP 任务结果](mcp.md#判断命令结果)共用一次判定。错误仅记录固定原因码，旧行不回填，日志开关和同步范围不变。仅支持 v26 的旧程序无法打开升级后的数据库。

## 文件应放在哪里

| 要修改的行为 | 入口 |
| --- | --- |
| 窗口生命周期、启动目录、应用包元数据 | `apps/desktop/src/main.rs`、`crates/platform/src/paths.rs`、`apps/desktop/macos/` |
| 搜索、分组、主机卡片、编辑抽屉 | `apps/desktop/src/hosts/` |
| 切换标签、关闭会话、会话焦点 | `apps/desktop/src/workspace/` |
| 色板、字形、输入法候选位置 | `apps/desktop/src/terminal/` |
| 方向键在 Vim 和 shell 中的不同编码、VT 回放 | `crates/terminal/` |
| 修改持久化记录 | `crates/vault/` 和相应的兼容性测试 |

`SshConnection` 在 `terust-ssh` 内管理认证后 transport 的生命周期。多个 channel 同时使用它时，关闭一个 channel 只结束对应会话。进行中的认证由调用者取消，未应答的指纹提示也会结束。`SftpConnection` 持有同一个连接的引用和独立的 SFTP 子系统通道。桌面文件浏览器通过 SSH 的已有指纹和凭据提示完成认证，用原始路径字节执行远端操作。

端口转发由 `terust-ssh` 的 `Forward` 持有认证连接和该规则的子流。Local 为每个本地连接打开一个 `direct-tcpip` 通道。Dynamic 先解析 SOCKS5 CONNECT，再把目标交给 SSH 服务端解析。Remote 通过 `tcpip-forward` 请求远端监听，按当前连接和监听地址路由 `forwarded-tcpip`，只连接规则配置的本地目标。停用时取消远端监听并结束该规则的子流。每条规则最多同时处理 64 个连接。

Vault 版本 18 在事务中重建 `local_forwarding`，保留旧 ID、主机关联、绑定和目标，将旧记录标记为 Local。Dynamic 的目标两列为空。删除主机后保留规则，重新指定主机后才能启动。桌面表单的空绑定地址按 `127.0.0.1` 保存。显式填写通配地址会扩大监听范围，Dynamic 提供的 SOCKS5 代理不要求客户端认证。

`TransferQueue` 在 SSH executor 上依次处理传输，每个任务持有文件通道引用，并通过 watch channel 发布独立的状态和进度。传输先写目标旁的临时文件，结束后再发布完整结果。桌面单文件上传和下载使用[内存断点](../crates/ssh/src/sftp/transfer/resume.rs)，暂停、等待连接和等待远端清理时让出队列。目录、本机复制、远端之间复制和 MCP 沿用原流程。断点不写入 Vault，退出应用后无法恢复。

[桌面重连](../apps/desktop/src/workspace/sftp/transfers/reconnect.rs)沿用 Autoreconnect 开关。传输中断后，按 1、2、4、8、15 秒间隔退避，之后每次等待 15 秒。每次从 Vault 重新读取登录信息，核对原始端点、用户名和已保存的指纹。需要输入密码、二次认证、重新信任或登录失败时，等待用户手动恢复。离线取消上传后只重试清理。若退出应用或放弃清理，服务器可能留下私有临时文件。

恢复上传时以服务器的实际临时文件长度为准，回读已上传部分与本地逐字节比较，再发送剩余部分。需要远端临时文件可读，并消耗相应的下载流量。恢复下载时重新计算本地临时文件的 SHA-256，与任务的增量摘要比较，核对远端属性、文件开头和断点前最多各 64 KiB。SFTP v3 的修改时间只有秒级精度，远端文件若在采样区以外被等长改写且属性未变，可能无法识别。覆盖本机 Unix 文件时核对原属主和组，保留原目标普通权限。进入上传最终属性设置与重命名阶段后，断线不会自动重放发布操作。

桌面上传和远程复制共用[远端文件发布流程](../crates/ssh/src/sftp/transfer/publish.rs)。SFTP v3 无法直接查询 umask。新文件需要超出 `0600` 的权限时，在同目录用来源普通权限独占创建空的 `.mode` 文件，读取实际模式后删除，以两者的交集作为最终权限。有效载荷只写入独立的 `.part` 文件，写入期间最多允许 `0600`。覆盖时用 lstat 记录目标的类型、权限、UID、GID、大小及修改时间，写完后核对目标，通过文件句柄设置并核验最终属性，关闭后再次核对目标，再原子重命名。属性比较和重命名是独立请求，无法排除最后一次检查与重命名之间的并发改动。

桌面的 SFTP 文件浏览器持有队列和传输记录，切回终端时保留浏览器实例。两侧的本机目录、选择器、认证任务和远端连接独立，重新打开标签时从工作区恢复先前本机窗格的路径。源窗格的 Actions 在本机与远端之间复制文件，任务记录其远端窗格。确认同名时先比较目标路径，执行时仍使用原子发布处理并发变化。重试从 Vault 重新认证后比较已验证的指纹、实际用户名和端点，再处理该任务的远端临时路径。

工作区按终端实体 ID 组合窗格，重连后用新实体更新原窗格。关闭单个窗格会把另一个终端恢复为普通标签。Vault 版本 12 在独立表保存主窗口最近一个完整分屏的主机 ID、尺寸比例和活动窗格。恢复后重新启动本地 Shell 或按正常 SSH 规则认证。

Vault 版本 13 为分组添加父级和可空的 SSH 端口，同时保留旧库分组名、主机 ID 与已保存的端口。主机的继承标记用于拨号时沿父级查找最近端口，主机覆盖优先。口令写入会在同一事务里重新核对当时的有效端口。标签字典独立于主机关联表，移除最后一个关联后仍可筛选该标签。批量移动按确认时的主机 ID 在同一事务内执行。

Vault v21 保留 v14 的 Snippets 主表，用独立的片段包、成员和目标表保存关联。删除主机只移除目标关联。删除片段包时，事务先移除用户确认的片段，如包中仍有新成员则回滚。同步通过稳定 ID 关联包与主机，先写入实体，再恢复关联。

Vault v22 将旧连接事件逐行迁移到本机 session_logs。桌面仅在显式开启后把会话输出交给 terust-terminal 的独立 VT 文本解析器。SSH 与串口从 Connected 起算，不读取键盘输入、认证应答或重连继承的屏幕。约每三秒在有新输出时写入后台快照，关闭时在同一事务保存待写输出和结束状态。自增 ID 和仅更新未结束记录的条件避免清空后恢复旧数据。

terust-vault 使用本机 Vault 密钥，按日志 ID 和字段区分 AES-256-GCM 附加认证数据。列表只解密摘要，正文按需解密。时间、会话类型和状态明文存放。日志不进入同步记录，定期保存输出也不会触发同步快照重算。

Vaults 和终端侧栏各有自己的 SnippetLibrary，前者自动保存有效编辑，后者显式保存。Vaults 的 Run 为所选主机建立 SSH 会话，只在首次连接成功后投递脚本。失败、编辑或重连会取消待投递脚本。终端侧栏的 Paste 和 Run 交给当前活动的终端实体，包括分屏的活动窗格。终端在已连接时才接受 Snippet，使用当前屏幕的括号粘贴模式，并为 Run 追加回车。多行 Paste 要求终端已启用括号粘贴，以便整段内容留在命令行。

## 数据兼容与测试

Terust 的早期数据库没有设置 `user_version`。Vault 按顺序在同一事务中迁移。版本 2 从已有主机回填分组，版本 3 增加主机密码密文和 Vault 钥匙串引用，保留主机 ID、私钥路径与已信任指纹。版本 4 增加每台主机的 Agent Forwarding 设置，旧记录默认为 Disabled，复制主机时继承该值。版本 5 在独立的 host_telnet 表保存可选的 Telnet 端口、用户名与加密密码。旧主机默认只有 SSH，移除 Telnet 会一并删除该协议的密文。版本 6 为已有 Telnet 配置补上默认编码 UTF-8，复制主机时继承所选编码。版本 7 用可空列保存 Telnet 的主题名称。NULL 表示继承默认，显式选择 Termius Dark 时保存该名称，复制时保留两者的区别。版本 8 在 hosts 表增加可空的 ssh_theme，旧主机继承默认 SSH 主题。复制会保留两个协议各自的选择。版本 9 保存每台主机的 Backspace 模式，旧记录继续使用默认的 DEL 字节。版本 10 增加 Keychain 密文表和可空的主机密钥引用，旧主机保留本地密钥路径。主机复制时沿用同一个密钥 ID。版本 11 增加本地转发规则，主机移除后规则保留端口和目标地址，可重新选择中间主机。主机资料和密码更新共用一个事务，复制主机时复制密文，删除时级联清理。移走最后一台主机后，分组仍可打开。高于当前支持版本的数据库会返回错误。

桌面向 `SshClient` 提供 `PrivateKeys` 接口。连接在验证服务端指纹后按密钥 ID 获取加密密钥，通过既有的私钥口令提示解锁。本地密钥解密由 Vault 负责，明文材料不进入 Hosts 记录或会话日志。

Keychain 的 ED25519 生成、私钥校验和 OpenSSH 公钥导出由 `terust-ssh` 提供。Vault 原样封存导入的私钥，重命名只更新标签，移除在同一事务内核对主机引用再删除。Vault 版本 15 额外保存新密钥可公开的算法名称，打开列表无需解锁私钥。旧密文、标签和 `KeyId` 关联保留，缺少算法的卡片显示 SSH key。

早期开发版也曾用版本 9 标记分组层级和策略。Vault 通过该版新增的 `inherit_forwarding` 字段识别它，保留现有分组父级，并在迁移中保存每台主机当时生效的转发和 SSH 主题。此路径也补上默认 Backspace 模式，保持主机 ID、密钥路径和口令密文。

- [存储兼容测试](../crates/vault/tests/compatibility.rs)覆盖旧库升级、并发首次信任与未知版本。
- [终端回放测试](../crates/terminal/tests/replay.rs)覆盖分段 UTF-8、宽字符、SGR、备用屏幕、设备应答、选择和输入模式。
- [跨平台会话集成测试](../apps/desktop/tests/macos_sessions.rs)从公共 API 连接真实 PTY 和独立认证服务，检查密码、keyboard-interactive 多轮问答、重试、取消、窗口尺寸、输出和退出码。macOS 和 Linux 还使用临时 OpenSSH。
- [Windows 启动检查](../scripts/test-windows.ps1)使用中文临时目录检查 Hosts 窗口与数据库。[MCP 回归](../apps/desktop/tests/mcp.rs)通过真实子进程检查 stdio、命名管道、DPAPI 与撤权。
- [Linux 测试脚本](../scripts/test-linux.sh)在无显示环境检查 CLI 分流和桌面启动保护，在 Xvfb 中启动桌面，使用独立 D-Bus 会话与临时密钥环验证磁盘库重开、SSH 凭据和本地 Worker 双设备同步。
- [工作区测试](../apps/desktop/src/workspace/tests.rs)通过 GPUI 窗口控件打开多个会话，检查关闭后台标签后的活动会话。
