# Terust

Terust 是基于 Rust 和 GPUI 的独立 macOS 终端客户端。数据默认保存在本机，可以自行部署同步服务，也可以按主机授权本机 MCP 客户端。

现在可以保存、编辑、搜索和分组 SSH 主机，打开本地 shell，或双击主机建立远端终端会话。SSH 支持交互输入密码、指定私钥和解锁加密私钥。主机指纹在首次确认后保存，后续不匹配会中止连接。

## 在 macOS 运行

在仓库根目录执行以下命令。当前验证环境为 Apple Silicon、Rust 1.100 和 Xcode Command Line Tools。GPUI 使用运行时 Metal 着色器。

```sh
cargo run --locked -p terust
```

以下命令生成本机开发包，并在 Finder 中启动它。

```sh
./scripts/build-app.sh
open target/Terust.app
```

运行 `./scripts/build-app.sh --release` 可生成 `target/release/Terust.app`。两种构建都会从 [Terust.png](apps/desktop/macos/Terust.png) 生成多尺寸应用图标，并对应用包进行本地签名。

默认数据库位于 `~/Library/Application Support/Terust/vault.sqlite3`。要在独立的空 Vault 里试用，可运行 `TERUST_DATA_DIR="$(mktemp -d)" cargo run --locked -p terust`。数据库保存主机资料、私钥路径和已确认的主机指纹。可在 Hosts 抽屉保存登录密码。密码密文存入 SQLite，Vault 加密密钥由 macOS 钥匙串保管。未保存的密码和加密私钥的口令在连接时输入。

## Known Hosts

在 **Vaults → Known Hosts** 查看已信任的 SSH 端点。使用 ⌘F 搜索，按 ⌘ 或 Shift 点选多条记录。右键 **Convert to Host** 会按原地址和端口新建主机，不带登录凭据。**Remove** 只移除已选指纹，下次连接时会再次要求核对。

**Import** 会将所选 OpenSSH `known_hosts` 文件中可识别的公钥指纹加入本机信任库，请只选择可信来源。支持明文主机名、IP、逗号分隔的别名及 `[地址]:端口`。保留已有指纹，跳过哈希名称、通配模式、证书机构、已撤销的密钥和同一端点存在多把不同公钥的记录。不会修改系统 SSH 文件。

## Snippets

在 **Vaults → Snippets** 新建脚本或片段包。填写 Script 后自动保存。单击选中，按 E 编辑，双击或按 Enter 运行。未指定目标时会打开主机选择器，默认记住所选目标。已有目标的片段会直接打开相应的 SSH 会话，连接成功后发送脚本。删除片段包也会删除包内片段，确认框显示两者的数量。

在终端侧栏里单击片段可展开 **Paste** 和 **Run**，两者只作用于当前终端。侧栏编辑需要点击 **Save**。打开 **Shell History** 会读取本机最近的 Bash 和 Zsh 历史，点击一条命令即将其保存为片段。启用同步后，所有片段都会同步，请留意命令参数中的敏感信息。

## 个人同步

打开 **Settings → Synchronization**，通过自托管 Cloudflare Worker 和 D1 配对多台设备。点击主窗口的云朵或选择 **Terust → Synchronization…** 也会直接进入此页。默认不联网同步，不需要 Terust 账号。创建时可选择是否同步托管密钥和已保存口令。先备份旧库，单独保管恢复码。首次打开会迁移到 Vault v26。使用片段包或保存执行目标前，请把参与同步的客户端都升级到支持这两项功能的版本。

[部署、首次启用、配对和恢复](docs/sync-design.md)

## macOS 菜单栏

用 ⌘L 打开本地终端，用 ⌘⌥S 选择串口设备。终端中可用 ⌘F 查找、⌘. 切换侧栏、⌘= 和 ⌘− 调整当前标签字号、⌘0 恢复默认值。在 Terust 菜单选择 Settings 或按 ⌘, 修改终端默认设置。

在 Settings → Terminal 中选择字体、字号、主题和终端行为。Terminal emulation type 决定新建本地和 SSH 会话的 `TERM`。启用 Autocomplete 后，在常见 shell 提示符后输入至少两个字符，点击建议可补全命令名。Import shell history 默认关闭。开启后仅为本地补全读取 Bash、Zsh 历史文件末尾各 256 KiB，在内存中提取命令名，不同步历史。

Shortcuts 支持 Mac、PC 和禁用方案。点击动作后按新组合键，Esc 取消，Delete 清除。SFTP 可移除通过本地文件 Open with… 保存的应用关联。以上偏好保存在本机。

开发版没有默认发布源。维护者可在构建时或启动前设置 `TERUST_UPDATE_URL`，指向返回 `{"tag_name":"v0.1.0"}` 这类 JSON 的 HTTPS 地址。选择 Check for Update 才会查询版本，应用不会自行安装更新。

## MCP 与 Agent

在 **Settings → MCP** 点击 **Connect Codex**，Terust 会启用 MCP、创建或复用客户端，并写入 Codex 配置。重启 Codex 后，在 **Host access** 选择主机。若未信任，点 **Verify Host** 核对指纹，确认无误后点 **Trust Host**。新客户端默认没有主机权限，选择权限后需单独确认 **Save Access**。

其他支持本机 stdio 的 Agent 可在 **Settings → MCP → Other agents** 下接入。为每个 Agent 单独 **Add Client**，把 **Copy Instructions** 复制的无令牌说明交给 Agent。配置生成后，用 **Copy Token** 在私有设置里补上令牌。[详细步骤](docs/mcp.md#其他-agent-手动接入)。完整 JSON、TOML 和令牌请勿发到聊天或提交到仓库。

MCP 与 Desktop 使用独立 SSH 会话。预授权任务在 Desktop 退出后仍可运行，需要逐条批准时请保持 Desktop 打开。**Vaults → Agent Activity** 可以查看连接、审批和取消任务。默认关闭 MCP，新客户端没有任何主机权限。启用 Logs 后，Agent 执行的命令和输出可能包含敏感信息。

重装或移动应用后，在 **Settings → MCP** 点击 **Repair** 更新路径和令牌。配置有效时显示 **Configured**，检测到活跃连接后显示 **Connected**。

[工具列表、授权范围、接入与排错](docs/mcp.md)

## 本机会话日志

**默认关闭。** 在 Settings → Logs → Personal 选择 Enabled，之后新开的本地终端、SSH 和串口会话会记录输出。升级后即使原来启用了连接事件，也需要手动开启。终端回显可能包含命令、口令或令牌。输出、用户与主机信息、书签和备注使用本机钥匙串中的 Vault 密钥加密，不参与同步。

在 Vaults → Logs 点击日期旁的图标切换排序，点击会话查看文字，Esc 返回。普通终端为每个目标保留最近的已结束会话。点击 Saved 列的书签长期保留会话，点击 Add a comment 编辑备注，回车或失焦保存，Esc 取消。每条会话保留约 1 MiB 的最近文本，开头的省略号表示旧内容已裁剪。全屏程序和光标重绘可能与终端画面不同。

在 **Vaults → Agent Activity → Recent activity** 点击任意记录可看详情。带终端图标的记录有命令或输出。仅在开启 Logs 时加密记录，所有 MCP 客户端合计保留最近 100 条有内容的记录，旧书签另行保留。没有留存的历史输出无法补录。

选择 Disabled 会停止当前记录，保留已有数据。Delete existing logs 经确认会清除本机日志、书签和备注，已打开的会话停止记录。

## 代码与验证

桌面入口在 `apps/desktop`，领域模型、存储、会话、PTY、SSH 和终端模拟器位于 `crates/`。依赖方向、会话生命周期、数据迁移和扩展位置见[架构说明](docs/architecture.md)。已有功能与兼容性变更见[更新记录](CHANGELOG.md)。

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

macOS 集成测试仅监听回环地址，临时生成测试密钥并启动系统自带的 `sshd`。终端回放可以单独用 `cargo test --locked -p terust-terminal` 执行。

## 安全与许可

提交问题前请阅读[安全说明](SECURITY.md)。请勿附上真实 Vault、终端记录、同步邀请或 MCP 令牌。

本项目的原创代码（含桌面端与自托管同步服务）按 [GNU GPL 第 3 版](LICENSE) 授权，仅适用第 3 版（`GPL-3.0-only`），不提供任何担保。第三方依赖保留各自的许可。详见[第三方声明与素材说明](THIRD_PARTY.md)。
