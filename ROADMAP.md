# Terust

当前发布范围与兼容性见[更新记录](CHANGELOG.md)。平台验证目前以 Apple Silicon macOS 为主。

## 公开源码验收

- [终端配色](apps/desktop/src/terminal/themes.rs)保留已有配置的主题名映射。[主机编辑测试](apps/desktop/src/hosts/tests.rs)验证 SSH 与 Telnet 的独立覆盖、继承和重开。
- [旧库回归](crates/vault/tests/compatibility.rs)验证已有 Vault 的迁移和配置保留。
- [本机 MCP 集成测试](apps/desktop/tests/mcp.rs)和[本地 Worker 验证](sync-server/cloudflare/test.mjs)使用独立测试数据。

## 发布前工作

持续验证 macOS 构建和回环集成测试。分发二进制文件前，根据目标平台补齐许可证、对应源码和签名。
