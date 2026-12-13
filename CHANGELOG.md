[Terust](README.md) · [简体中文](#中文版)

# Terust 0.1.0 · Development

Tested on Apple Silicon macOS. Build from source using the [desktop guide](docs/guide.md).

- Open SSH sessions, organize hosts and groups, transfer files and use local, remote or dynamic forwarding.
- Keep data on this Mac or pair devices through a personal Cloudflare Worker and D1 database.
- Connect local MCP clients with separate grants per host. MCP is disabled initially.
- Terminal settings and host previews now share 64 Terust palettes. Old theme names map to new colors without rewriting the saved name on read.
- Back up your vault before upgrading to schema v26. Keep databases, invitations, recovery codes and MCP tokens out of source control.

## 中文版

**Terust 0.1.0 开发版**

当前验证平台为 Apple Silicon macOS。

- 可以分组管理 SSH 主机，在终端和 SFTP 间切换，使用本地、远程及动态端口转发。
- 默认将数据保存在本机。个人同步需要自托管 Cloudflare Worker 和 D1，每个实例供一个人的设备配对。
- 本机 MCP 接入默认关闭。连接客户端后，按主机单独授予权限。
- 终端、设置及主机预览共用 64 套 Terust 配色。升级后旧主题名会匹配到新的相近配色，实际颜色会改变。读取时保留原来的配置，重新选择主题时保存新名称。
- 升级到 v26 前请备份 Vault。不要把本机数据库、邀请码、恢复码或 MCP 令牌放进源码仓库。
