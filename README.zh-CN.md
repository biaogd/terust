<p align="center"><img src="apps/desktop/macos/Terust.png" width="92" alt="Terust 应用图标"></p>

# Terust

**适用于 macOS、Windows 和 Linux 的 SSH 与 SFTP 客户端，支持通过 MCP 授权 Agent 操作主机。**

[English](README.md) · 简体中文 · [正式版 v0.2.6](#安装-terust) · [桌面使用指南](docs/guide.zh-CN.md) · [同步部署](docs/sync-design.md) · [MCP 接入](docs/mcp.md)

用 Terust 管理主机、打开终端、传输文件和转发端口。Vault 保存在本机，无需注册账号。加密同步和 MCP 默认关闭。

![两个 SSH 标签页，终端显示服务健康检查，右侧是常用命令](docs/screenshots/terminal.jpg)

*截图来自 macOS，使用虚构主机、模拟终端输出和示例任务。*

## 安装 Terust

从 [Terust v0.2.6](https://github.com/biaogd/terust/releases/tag/v0.2.6) 下载对应平台的安装包和 [SHA256SUMS](https://github.com/biaogd/terust/releases/download/v0.2.6/SHA256SUMS)，安装前请按[安装与校验步骤](docs/release.md#安装与校验)核对文件。

| 平台 | 下载 | 签名状态 |
| --- | --- | --- |
| macOS · Apple Silicon | [DMG](https://github.com/biaogd/terust/releases/download/v0.2.6/Terust-0.2.6-macOS-arm64-adhoc.dmg) | 临时签名，未经 Apple 公证 |
| Windows · x64 | [Setup EXE](https://github.com/biaogd/terust/releases/download/v0.2.6/Terust-0.2.6-Windows-x64-Setup.exe) | 未签名 |
| Ubuntu 24.04 · amd64 | [DEB](https://github.com/biaogd/terust/releases/download/v0.2.6/Terust-0.2.6-Linux-amd64.deb) | 未签名 |
| Linux · x86_64，glibc 2.39+ | [tar.gz](https://github.com/biaogd/terust/releases/download/v0.2.6/Terust-0.2.6-Linux-amd64.tar.gz) | 未签名，[手动安装](docs/release.md#linux-x86_64-archive) |

**升级前请退出 Terust 和所有 MCP 客户端，备份整个 Vault 目录。** v0.2.6 首次打开旧库会升级到 v32。v0.2.2 至 v0.2.5 已使用 v32。v0.2.3 之前的版本无法识别新增的 MCP 权限档位。回退到 v0.2.2-beta.2 或更早版本需恢复[升级前的备份](docs/guide.zh-CN.md#安装与升级)。

v0.1.2 至 v0.2.5 用户可在 [Settings → Version](docs/guide.zh-CN.md#应用内更新) 检查更新。v0.1.1 或更早版本请手动安装 v0.2.6。

打开 **Vaults → Hosts → New host** 添加第一台服务器。要打开本地终端，macOS 按 `⌘L`，Windows 和 Linux 按 `Ctrl+Shift+L`。主机指纹验证、文件传输和更多快捷键见[桌面使用指南](docs/guide.zh-CN.md)。

## 通过 MCP 使用 Agent

在 **Settings → MCP** 接入 Codex、Claude Code、Cursor 或其他 [MCP 客户端](docs/mcp.md)。每个新客户端的主机列表默认为空。核对测试主机指纹后，打开 **Enable host access** 并保存默认的 **Ask Before Changes**。`uptime` 等内置巡检自动执行，其余命令需在 Terust 确认。选择 **Read Only** 可直接拒绝其余命令。

在 SFTP 旁打开 [Agents](docs/mcp.md#agents-任务视图)，可按任务查看跨主机操作。使用 `upload_file` [上传本机文件](docs/mcp.md#一次上传一个本机文件)时，每个文件只需调用一次并在 Terust 确认。

| Agents → Overview | Agents → Activity |
| --- | --- |
| [![三个 MCP 客户端，Codex 正在两台主机上检查 API](docs/screenshots/agents.jpg)](docs/screenshots/agents.jpg) | [![展开后台服务检查，api-west 上的命令返回退出码 3](docs/screenshots/activity.jpg)](docs/screenshots/activity.jpg) |
| 查看在线客户端、运行中的任务和需要处理的异常。 | 展开任务，按主机查看每步结果和耗时。 |

Agent 使用独立的 SSH 会话，无需提前打开终端。默认通过 stdio 接入，也可以在桌面端开启[本机 HTTP](docs/mcp.md#可选的本机-http)。如需保留后续命令和输出，请先开启 **Settings → Logs → Personal**。

## 日常操作

| [主机管理](docs/guide.zh-CN.md#连接服务器) | [端口转发](docs/guide.zh-CN.md#端口转发) |
| --- | --- |
| [![深色模式下的主机与分组](docs/screenshots/hosts.jpg)](docs/screenshots/hosts.jpg) | [![浅色模式下编辑 PostgreSQL 本地转发规则](docs/screenshots/forwarding.jpg)](docs/screenshots/forwarding.jpg) |
| 管理分组、导入 CSV、复用密钥。 | 配置本地、远程或动态 SOCKS 转发。 |

- **[终端](docs/guide.zh-CN.md#终端与文件)** 支持分屏、搜索回滚内容、串口和 64 套配色。标签较多时，点击 **…** 搜索标签。
- **SFTP** 支持双栏传输和重名处理。应用运行期间，单文件上传和下载可暂停、校验和续传。
- **[命令片段](docs/guide.zh-CN.md#复用命令)** 可以按用途分包，粘贴到当前终端检查，或在指定主机运行。
- **[会话日志](docs/guide.zh-CN.md#日志与排错)** 默认关闭。开启后可添加书签和备注，日志只在本机加密保存。
- **[多设备同步](docs/sync-design.md)** 使用自托管的 Cloudflare Worker 和 D1。客户端在上传前加密，默认排除已保存的口令和托管密钥。在 **Settings → Sync** 配对设备，悬停右上角云朵图标查看状态。恢复码和备份请分开保管。

## 从源码运行

### macOS

**开发版 · 已在 Apple Silicon 验证 · Rust 1.100.0 和 Xcode Command Line Tools**

在源码根目录执行下面的命令，用独立的空 Vault 试用。

```sh
TERUST_DATA_DIR="$(mktemp -d)" cargo run --locked -p terust
```

按 **⌘L** 打开本地终端，或从 **Vaults → Hosts → New host** 添加你有权访问的服务器。首次连接前请核对主机指纹。试用目录是临时的。需要长期保存时，退出试用版，直接运行 `cargo run --locked -p terust`。

发布包默认包含 Docker 和 Monitor，可在 **Settings → Plugins** 管理。使用 Node.js 20.19+ 和 [npm SDK 与 CLI](docs/plugin-tsx.md#用-npm-独立开发) 可独立开发插件，无需下载 Terust 源码。

要生成带本地签名的 macOS 应用包，请先安装 Bun 1.5.0 和 Zig 0.16.0，再在同一目录执行下面的命令。

```sh
rustup target add wasm32-unknown-unknown
./scripts/build-app.sh --release
open target/release/Terust.app
```

[安装、数据位置与升级](docs/guide.zh-CN.md#安装与升级) · [更新记录](CHANGELOG.md)

### Windows

Windows x64 可[校验未签名安装包](docs/release.md#windows-与-ubuntu)，运行 `Terust-<版本号>-Windows-x64-Setup.exe`，然后从开始菜单启动 Terust。以下工具仅在源码构建时需要。

在 64 位 Windows 桌面上安装 Rust 1.100.0 MSVC 工具链、Visual Studio Build Tools 的“使用 C++ 的桌面开发”组件、Windows SDK 和 CMake。在仓库根目录打开 PowerShell 并运行以下命令。

```powershell
cargo run --locked -p terust
```

从 Hosts 工具栏点 **Terminal** 打开本地 ConPTY 终端，默认使用 `ComSpec` 指定的 Shell。Vault 位于 `%LOCALAPPDATA%\Terust`，通过当前 Windows 账户的 DPAPI 保护设备密钥。换电脑时请用同步配对。SFTP 保留远端 Unix 权限编辑，本地禁用 Unix 权限编辑，并拒绝无法安全保存到 Windows 的文件名。

### Linux

Ubuntu 24.04 amd64 可[校验并安装 DEB](docs/release.md#windows-与-ubuntu)。提供 [Linux x86_64 通用包](docs/release.md#linux-x86_64-通用包)的版本也可以解压 `.tar.gz`，进入解压目录运行 `./bin/terust`。需要 glibc 2.39 或更高版本及桌面运行库。如需从源码构建，请按以下步骤操作。

Ubuntu 24.04 x86_64 需要 Rust 1.100.0、X11 或 Wayland 桌面会话及可用的 Vulkan 驱动。安装以下依赖后，在仓库根目录用普通用户启动 Terust。

```sh
sudo apt-get install build-essential pkg-config cmake libfontconfig1-dev libxkbcommon-x11-dev \
  libwayland-dev libx11-xcb-dev libssl-dev libvulkan-dev mesa-vulkan-drivers \
  fonts-dejavu-core fonts-noto-cjk gnome-keyring xdg-utils
cargo run --locked -p terust
```

从 Hosts 工具栏点 **Terminal** 打开本地终端。请使用带输入设备的图形桌面会话。未提供输入席位（`wl_seat`）的无头 Wayland 环境可能导致 GPUI 启动时崩溃。

保存凭据或配对同步前，请先解锁 Secret Service 的默认密钥环。Vault 存放在 `$XDG_DATA_HOME/terust`，通常为 `~/.local/share/terust`。换设备时请通过同步配对，单独复制数据库不包含设备密钥。

### Windows 和 Linux 桌面操作

点击标签栏的 **Settings** 或按 `Ctrl+,` 打开设置，用 `Ctrl+W` 关闭设置窗口。新用户默认使用 **PC hotkeys**。已有配置会保留，可在 **Settings → Shortcuts** 切换方案或改键。

| 操作 | 默认快捷键 |
| --- | --- |
| 新窗口、新标签、本地终端 | `Ctrl+Shift+N`、`Ctrl+Shift+T`、`Ctrl+Shift+L` |
| 切换、反向切换、关闭标签 | `Ctrl+Tab`、`Ctrl+Shift+Tab`、`Ctrl+Shift+W` |
| 命令面板、跳转 | `Ctrl+Shift+K`、`Ctrl+Shift+J` |
| 终端复制、粘贴、搜索 | `Ctrl+Shift+C`、`Ctrl+Shift+V`、`Ctrl+Shift+F` |
| 调大、调小、重置终端字号 | `Ctrl+=`、`Ctrl+-`、`Ctrl+0` |

终端中 `Ctrl+C` 仍会发送给 Shell。普通输入框使用 `Ctrl+C` 和 `Ctrl+V`。SFTP 本地面板支持用系统默认应用打开常见文本、图片和 PDF，请在系统设置中更改关联。

## 参与项目

Terust 使用 Rust 和 GPUI 开发。[贡献指南](CONTRIBUTING.md#中文贡献指南)介绍开发环境、架构和测试。报告漏洞或分享诊断信息前，请先阅读[安全说明](SECURITY.md#安全说明)。

[GPL-3.0-only](LICENSE) · [第三方依赖与素材说明](THIRD_PARTY.md)
