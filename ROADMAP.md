# Terust

当前发布范围与兼容性见[更新记录](CHANGELOG.md)。安装包覆盖 Apple Silicon macOS、Windows x64 和 Ubuntu 24.04 amd64，另提供 Linux x86_64 通用压缩包。

## 公开源码验收

- **v0.2.8 · Docker、Monitor 与插件宿主**。参照 macOS Termius 10.4.1 的 SSH 会话、设置与主题。插件属于 Terust 扩展，原版同场景待对照。[宿主回归](apps/desktop/src/plugins/tests.rs)覆盖插件窗口和 SSH 集成。[Docker 测试](plugins/docker/tests/manager.test.ts)与 [Monitor 测试](plugins/monitor/tests)覆盖资源管理、免密 sudo、采样和图表。[SolidJS 测试](packages/tests)覆盖组件与增量更新。

- **v0.2.8 · MCP 审批滚动条**。macOS Termius 10.4.1 未见对应 MCP 入口。[审批浮窗测试](apps/desktop/src/agents/approval/tests.rs)检查滚动条在请求视口内的布局。

- **v0.2.6 · MCP 混合巡检与 Jev 复核**。macOS Termius 10.4.1 未见对应 MCP 入口。Terust 可在一次调用中按顺序执行系统检查和授权目录内的文件查询。[组合测试](crates/automation/src/readonly/tests/combinations.rs)、[模拟接口测试](crates/automation/src/jev/tests.rs)和[回环 SSH 测试](apps/desktop/tests/mcp.rs)覆盖条件执行、授权边界和脱敏模板。沿用 Vault v32。

- **v0.2.6 · 连接日志滚动**。参照 macOS Termius 10.4.1 的认证失败页和离线重试页。Terust 对超长日志增加横向和纵向滚动，原版横向滚动待对照。[桌面回归](apps/desktop/src/terminal/tests.rs)覆盖窄窗口下的行尾、末行、完整复制和重试按钮。

- **v0.2.5 · SSH 连接诊断**。连接失败时显示失败阶段和错误详情。[会话测试](apps/desktop/src/terminal/tests.rs)覆盖重试、日志和凭据保护。

- **v0.2.5 · MCP 命令审批**。macOS Termius 10.4.1 未见对应 MCP 入口。Terust 在本机分析整批命令，展示审批原因和风险位置。可选的 [Jev 只读复核](docs/mcp.md#jev-只读复核)默认关闭。[规则测试](crates/automation/src/readonly/tests.rs)和[模拟接口测试](crates/automation/src/jev/tests.rs)覆盖授权范围、脱敏、置信度阈值、超时和缓存失效。沿用 Vault v32。

- **v0.2.5 · Settings**。参照 macOS Termius 10.4.1 的设置窗口和分区。Terust 精简设置控件，调整同步按钮位置。[桌面回归](apps/desktop/src/workspace/tests.rs)和[同步测试](apps/desktop/src/sync.rs)覆盖 720 和 1100 点宽度下的布局。

- **v0.2.4 · macOS MCP 审批通知**。macOS Termius 10.4.1 未见对应 MCP 入口。Terust 可在后台发送包含客户端、操作和任务名的通知，默认关闭，审批保留在应用内。[通知测试](apps/desktop/src/agents/approval/notifications/tests.rs)覆盖授权、去重、超时和撤销。独立测试包在 macOS 27.0 验证系统投递。详见[配置说明](docs/mcp.md)。

- **v0.2.4 · Settings**。参照 macOS Termius 10.4.1 的应用菜单与设置分区。移除独立同步菜单，保留云朵图标和 Settings → Sync。[同步回归](apps/desktop/src/sync.rs)覆盖窗口复用和配对状态。[下拉框测试](apps/desktop/src/workspace/settings/mcp.rs)覆盖权限切换、主机名显示和窄窗口布局。

- **v0.2.3 · Agents 重试结果汇总**。macOS Termius 10.4.1 未见对应 Agents 入口。修复重试成功后任务仍显示 Failed 的问题。沿用 Vault v32，旧上传记录按[兼容规则](docs/mcp.md#agents-任务视图)汇总。[GPUI 回归](apps/desktop/src/agents/approval/tests.rs)重放十步部署中第三步本机文件不可用、第六步重传成功的情形，检查 Needs attention 和 Activity。[分组测试](apps/desktop/src/agents/groups.rs)覆盖不同目标、主机、授权、并发和未确定结果。

- **v0.2.3 · MCP 主机权限**。macOS Termius 10.4.1 主窗口和 Settings 未见对应入口。Terust 提供独立启用开关、Read Only、Ask Before Changes、Full Access 和两个高级选项。沿用 Vault v32。详见[权限和巡检范围](docs/mcp.md#权限和日志)。[设置测试](apps/desktop/src/workspace/settings/mcp.rs)覆盖主机切换和默认档位。[巡检规则](crates/automation/src/readonly/tests.rs)和[权限测试](crates/automation/src/jobs/tests.rs)覆盖参数校验、脚本、SFTP 和审批超时。[stdio](apps/desktop/tests/mcp.rs) 与 [HTTP](apps/desktop/tests/support/mcp_http.rs) 通过隔离的本机 OpenSSH 验证免审批巡检和未知命令处理。

- [v0.2.2 正式版](releases/v0.2.2.md) 汇总 Agents、跳板链、Hosts 连接选项、MCP 单次上传与终端修复。沿用 beta.3 的 Vault v32，从 v0.2.1 等旧版本升级前请备份整个 Vault。

- **MCP 本机文件上传，v0.2.2**。macOS Termius 10.4.1 的主窗口和 Settings 未见 MCP 入口。Terust 的 [upload_file](docs/mcp.md#一次上传一个本机文件) 支持逐文件审批后流式上传，保留 Base64 输入和 Vault v32。[OpenSSH 回环测试](apps/desktop/tests/support/mcp_upload.rs)通过 stdio 和本机 HTTP 分别上传 2 MiB 加 17 字节的文件，核对任务、审批、审计条数和完整内容。[权限测试](crates/automation/src/jobs/tests.rs)覆盖未授权、目录越界、桌面离线和审批过期。[SFTP 测试](crates/ssh/src/sftp/transfer/staged.rs)验证文件长度变化、取消和写入失败时保留原文件。

- **Host Details 字号，v0.2.2**。参照 macOS Termius 10.4.1 的高级选项、凭据和标签，New Host 与 Host Details 采用 14 px 正文和 12 px 辅助文字。[GPUI 回归](apps/desktop/src/hosts/tests.rs)在新建、窄窗口和保存重开后展开高级选项，检查 Agent Forwarding 与 Mosh 的实际排版字号均为 14 px。

- [v0.2.2-beta.3 预览版](releases/v0.2.2-beta.3.md) 支持 SSH、SFTP、端口转发和 MCP 跳板链。首次打开旧库会升级到 Vault v32，请在升级前退出应用和 MCP 客户端，备份完整 Vault。[兼容性测试](crates/vault/tests/compatibility.rs)覆盖旧库迁移及重开。

- 参照 macOS Termius 10.4.1 的 Hosts、Host Chaining、SSH 高级选项、协议菜单、证书、FIDO2 和 Mosh 设置。[桌面测试](apps/desktop/src/hosts/tests.rs)覆盖保存与重开。[回环测试](apps/desktop/tests/macos_sessions.rs)覆盖 OpenSSH 用户证书、代理、编码和可选 Mosh 通信。[独立 Agent 测试](crates/ssh/src/fido.rs)使用合成凭据。真实安全密钥、串口设备和 Mosh 漫游仍待验证。

- Agents 是 Terust 扩展。[MCP 跳板链测试](apps/desktop/tests/support/mcp_chain.rs)覆盖 stdio、本机 HTTP、逐跳验证和失败时禁止直连。[Host access 测试](apps/desktop/src/agents/view.rs)覆盖全部主机、筛选及撤权。

- [v0.2.2-beta.2 预览版](releases/v0.2.2-beta.2.md) 包含 Agents 任务聚合、Vim 滚轮、复制时遮盖隐藏文字、未开启括号粘贴时的换行保护和 SSH 重连状态重置。沿用 Vault v30。正式版用户需在首次打开预览版前备份整个 Vault。

- [终端测试](apps/desktop/src/terminal/tests.rs)覆盖复制时遮盖隐藏文字，以及关闭括号粘贴时拦截带换行的输入。macOS Termius 10.4.1 实测会直接发送两行，Terust 增加了拦截提示。[回环 SSH 测试](apps/desktop/src/workspace/tests/network.rs)验证重连后保留历史并重置显示模式。

- [Vim 滚轮测试](apps/desktop/tests/macos_sessions.rs)覆盖本地终端和回环 OpenSSH。参照 macOS Termius 10.4.1，在 Vim 开启鼠标上报时滚动正文，关闭上报时用方向键移动光标。

- **[v0.2.2-beta.1 预览版](releases/v0.2.2-beta.1.md)**。Agents 为 Terust 扩展，macOS Termius 10.4.1 未对照此场景。使用独立 Vault 和本机 OpenSSH 验证同名任务隔离、跨主机分组、实时输出、并发审批、取消、过期和撤权。[桌面测试](apps/desktop/src/agents/approval/tests.rs)、[HTTP 会话测试](apps/desktop/tests/support/mcp_http.rs)和 [Vault v30 迁移测试](crates/vault/tests/compatibility.rs)覆盖这些流程及升级兼容性。使用前请退出应用和 MCP 客户端并备份完整 Vault。

- **v0.2.1**。[SSH 协商测试](apps/desktop/tests/support/ssh_algorithms.rs)覆盖指纹验证、认证、终端输出、命令执行与 SFTP 换钥。在 macOS 回环 OpenSSH 10.3p1 上逐项验证 12 个密钥交换名称搭配 AES-128-GCM。macOS Termius 10.4.1 的 Quick Connect 握手通告了新增 11 项中的 9 项，另两个 SNTRUP761/X25519 名称用于兼容 OpenSSH。

- **v0.2.0**。[三平台检查](https://github.com/biaogd/terust/actions/runs/49825583419)覆盖 [MCP 会话隔离](crates/automation/src/engine/tests.rs)、[本机 HTTP](apps/desktop/tests/support/mcp_http.rs)、[配置切换](crates/mcp/src/config/transport.rs)和旧 Vault 升级。stdio 保持默认，HTTP 需要手动启用。MCP 是 Terust 扩展，macOS Termius 10.4.1 未对照该场景。

- [SFTP 单文件续传](apps/desktop/src/workspace/sftp/transfers/reconnect/tests.rs)验证断线重试、暂停、继续、取消和撤销信任。[文件权限测试](apps/desktop/tests/support/sftp_permissions.rs)覆盖上传与远程复制。[标签测试](apps/desktop/src/workspace/launcher/tests.rs)验证 SFTP 在宽、窄窗口的点击区域。入口参照 macOS Termius 10.4.1，断点续传按 Terust 的交互验收。

- [MCP 任务状态](crates/automation/src/jobs/tests.rs)和[回环 SSH 断线测试](apps/desktop/tests/support/mcp_recovery.rs)覆盖取消、超时、结果未知、退出码与命令执行次数。MCP 属于 Terust 扩展，macOS Termius 10.4.1 未对照此交互。
- [终端回滚测试](crates/terminal/src/scrollback.rs)检查 1 万行历史在窗口缩放后的内存、内容、选区和搜索。[桌面测试](apps/desktop/src/terminal/tests.rs)验证停止调整尺寸后才分批回收。

- [顶栏同步图标回归](apps/desktop/src/sync.rs)检查已同步、同步中和失败三种状态的图标、按钮尺寸和同步设置入口。自托管同步为 Terust 扩展。
- [多标签回归](apps/desktop/src/workspace/launcher/tests.rs)参照 macOS Termius 10.4.1 在独立窗口中打开 2、3、5 个标签和通过三点按钮跳转的行为，覆盖窄窗口、横向滚动、选中标签可见性和焦点恢复。
- [桌面 SSH 网络恢复](apps/desktop/src/workspace/tests/network.rs)沿用 macOS Termius 10.4.1 的原标签重连方式，系统离线提示与超时阈值为 Terust 扩展。[三平台测试](https://github.com/biaogd/terust/actions/runs/49287903122)验证系统监听器启动与释放、模拟网络变化下的回环 SSH 重连、输入隔离和关闭自动重连。另在 Linux 隔离容器验证网卡断开和恢复通知。
- [Linux x86_64 通用包](scripts/archive-linux.sh)沿用桌面交互，macOS Termius 10.4.1 未对照此分发方式。用 v0.1.3 二进制在 Ubuntu 24.04 和 Debian 13 的 Xvfb 环境运行[启动测试](scripts/test-linux.sh)，覆盖解压启动、新标签、本地终端、设置和第二窗口。
- [MCP 审批测试](apps/desktop/src/agents/approval/tests.rs)覆盖终端焦点、多窗口共享请求、连续点击保护和本机 SSH 允许与拒绝。审批是 Terust 扩展，macOS Termius 10.4.1 未对照此交互。
- [主机列表回归](apps/desktop/src/hosts/tests.rs)覆盖窗口缩放、网格列数变化和编辑抽屉开合。布局参照 macOS Termius 10.4.1 的网格与列表。
- [终端配色](apps/desktop/src/terminal/themes.rs)保留已有配置的主题名映射。[主机编辑测试](apps/desktop/src/hosts/tests.rs)验证 SSH 与 Telnet 的独立覆盖、继承和重开。
- [旧库回归](crates/vault/tests/compatibility.rs)验证已有 Vault 的迁移和配置保留。
- [本机 MCP 集成测试](apps/desktop/tests/mcp.rs)和[本地 Worker 验证](sync-server/cloudflare/test.mjs)使用独立测试数据。

## 发布前工作

持续验证三平台原生构建、回环集成测试和[安装包校验](docs/release.md#安装与校验)。正式签名分发和跨版本升级仍待验证。
