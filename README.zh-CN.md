<p align="center"><img src="apps/desktop/macos/Terust.png" width="92" alt="Terust 应用图标"></p>

# Terust

**macOS 上的 SSH 客户端，支持本地管理主机、自托管同步和 MCP。**

[English](README.md) · 简体中文 · [桌面使用指南](docs/guide.zh-CN.md) · [同步部署](docs/sync-design.md) · [MCP 接入](docs/mcp.md)

在同一个窗口里打开终端、通过 SFTP 传文件、配置端口转发。主机资料默认保存在这台 Mac 上。无需注册账号，也无需部署同步服务就能使用桌面功能。跨设备同步和 Agent 访问默认关闭。

![两个 SSH 标签页，终端显示服务健康检查，右侧是常用命令](docs/screenshots/terminal.jpg)

*截图来自 macOS 上的 Terust 预览窗口，使用独立测试库、虚构主机和模拟终端输出。*

## 安装 macOS 版本

前往 [Terust v0.1.0](https://github.com/biaogd/terust/releases/tag/v0.1.0) 下载 Apple Silicon 版 DMG 和 `SHA256SUMS`，打开镜像前请按[安装与校验步骤](docs/release.md#安装与校验)核对文件。此预览版采用临时签名，未经 Apple 公证。如果 macOS 阻止打开，可按下方步骤从源码构建。

## 从源码运行

**开发版 · 已在 Apple Silicon 验证 · Rust 1.100.0 和 Xcode Command Line Tools**

在源码根目录执行下面的命令，用独立的空 Vault 试用。

```sh
TERUST_DATA_DIR="$(mktemp -d)" cargo run --locked -p terust
```

按 **⌘L** 打开本地终端，或从 **Vaults → Hosts → New host** 添加你有权访问的服务器。首次连接前请核对主机指纹。试用目录是临时的。需要长期保存时，退出试用版，直接运行 `cargo run --locked -p terust`。

想生成带本地签名的 macOS 应用包，在同一目录执行下面两条命令。

```sh
./scripts/build-app.sh --release
open target/release/Terust.app
```

[安装、数据位置与升级](docs/guide.zh-CN.md#安装与升级) · [更新记录](CHANGELOG.md)

## 日常操作

| [主机管理](docs/guide.zh-CN.md#连接服务器) | [端口转发](docs/guide.zh-CN.md#端口转发) |
| --- | --- |
| [![深色模式下的主机与分组](docs/screenshots/hosts.jpg)](docs/screenshots/hosts.jpg) | [![浅色模式下编辑 PostgreSQL 本地转发规则](docs/screenshots/forwarding.jpg)](docs/screenshots/forwarding.jpg) |
| 管理分组、导入 CSV、复用密钥。 | 配置本地、远程或动态 SOCKS 转发。 |

- **终端**支持搜索回滚内容、分屏、串口和 64 套配色。
- **SFTP** 可以并排浏览两个位置、批量复制文件并处理重名冲突。
- **[命令片段](docs/guide.zh-CN.md#复用命令)** 可以打包管理，粘贴到当前终端检查，或在指定主机上运行。
- **日志**可按需开启。输出、书签和备注加密保存在本机。

## 可选功能

**[多台 Mac 同步](docs/sync-design.md)** 使用自己部署的 Cloudflare Worker 和 D1，每个实例服务一个人的 Vault。客户端在上传前加密数据，默认不包含已保存的口令和托管密钥。恢复码和备份请分开保管。

**[接入 Agent](docs/mcp.md)** 使用本机 MCP 进程。打开 **Settings → MCP → Connect Codex**，或手动配置其他 stdio 客户端。新客户端默认没有主机权限。可以在桌面逐次审批命令，在 **Agent Activity** 查看执行结果。

## 参与项目

Terust 使用 Rust 和 GPUI 开发。[贡献指南](CONTRIBUTING.md#中文贡献指南)介绍开发环境、架构和测试。报告漏洞或分享诊断信息前，请先阅读[安全说明](SECURITY.md#安全说明)。

[GPL-3.0-only](LICENSE) · [第三方依赖与素材说明](THIRD_PARTY.md)
