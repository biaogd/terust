[Terust](README.md) · English · [简体中文](#安全说明)

# Security

## Report a vulnerability

If private reporting is enabled, select **Security → Report a vulnerability**. Otherwise ask for a private contact channel without describing the vulnerability in public. Include the revision, platform, expected behavior and a minimal reproduction with fictional data.

Never attach a vault, private key, full client configuration, pairing invitation, recovery code, raw session transcript or unreviewed screenshot. Revoke or rotate exposed credentials promptly. Deleting a file from the latest commit does not remove it from older revisions.

## Local data and integrations

- Use local HTTP only on a trusted machine. The client sends a bearer token to a fixed loopback port. Start Desktop first, check the listener and never forward that port. Prefer stdio on shared systems.
- Verify SSH fingerprints independently. Start each agent with the narrowest necessary [host and file permissions](docs/mcp.en.md#grant-access). Tool results may reach the agent's provider.
- Back up data separately from the recovery code. Compare device IDs on both screens. Use a separate [Worker and D1 instance](docs/sync.md) for each person's vault. Keep deployment-specific values in the ignored `wrangler.local.jsonc`.
- Review saved snippets and terminal output before sharing diagnostics. Snippets can sync even when credential sync is disabled. The sync protocol has not had an independent audit.

## Dependency checks

From a clean checkout with Rust 1.100.0 and Node.js 24, run the following checks. CI also scans Git history, checks workflows and repeats dependency scans weekly.

```sh
cargo install cargo-audit --locked --version 0.23.0
node scripts/check-dependencies.mjs
npm audit --prefix sync-server/cloudflare --include=dev --ignore-scripts --audit-level=moderate
```

Vulnerabilities, yanked crates, unreviewed RustSec soundness warnings and moderate or higher npm findings fail the checks. Unmaintained crates remain visible for review. Only the three documented [git2 test warnings](#依赖审计) are allowed for git2 0.20.4. GPUI test support uses `Repository::init` for temporary repositories and never calls `DiffBinaryFile::data`. The normal and build dependency graphs for Apple Silicon macOS, x64 Linux and x64 Windows MSVC must exclude git2.

After changing Cargo.lock, run `node scripts/check-dependencies.mjs --print-inventory` and check each change against [THIRD_PARTY.md](THIRD_PARTY.md). Use `npm ci --ignore-scripts` in `sync-server/cloudflare` to test locked Worker dependencies. Run the [pre-publication checks](#源码发布前) on a clean checkout. Gitleaks cannot inspect the text in a screenshot.

---

[返回 Terust](README.zh-CN.md) · [English](#security) · 简体中文

# 安全说明

## 报告问题

若仓库已启用私密漏洞报告，请使用 Security → Report a vulnerability。没有私密渠道时，可在公开问题中只请求建立私密联系方式。不要公开漏洞细节、复现凭据或真实主机信息。

请提供版本、操作系统、预期行为和使用虚构数据的最小复现步骤。请勿上传 Vault 或备份、私钥、MCP 客户端配置、配对邀请、恢复码、原始终端日志、云平台凭据或未脱敏的截图。

## 本机与自托管

- 保留旧库的离线备份，单独保管恢复码。新设备加入前核对双方的配对信息。每个使用者应自行部署独立的 Worker 和 D1。详见[同步与恢复](docs/sync-design.md)。
- 本机 HTTP 会将令牌发往固定的回环端口。仅在可信设备上使用，先启动桌面并确认监听正常，不要转发该端口。多人共用的设备建议使用 stdio。
- 通过独立渠道核对 SSH 主机指纹。仅向可信 Agent 授予必要的主机、文件和日志权限。详见[MCP 权限](docs/mcp.md)。
- Snippets 和终端输出可能包含敏感数据。分享脚本、启用日志或同步前先检查内容。
- 怀疑令牌或密钥泄露时，先撤销或轮换相关凭据，再排查副本和使用记录。只从最新提交删除文件无法清除旧历史。

## 依赖审计

在仓库根目录使用 Rust 1.100.0、Node.js 24 和 cargo-audit 0.23.0 执行以下检查。CI 每周重新拉取 RustSec 公告，检查 Cargo.lock、npm 锁文件和 Git 历史。Dependabot 每周检查 Cargo、npm 与 GitHub Actions 的可用更新。

```sh
cargo install cargo-audit --locked --version 0.23.0
node scripts/check-dependencies.mjs
npm audit --prefix sync-server/cloudflare --include=dev --ignore-scripts --audit-level=moderate
```

- RustSec 漏洞、撤回版本和未评估的健全性警告会使检查失败。停止维护的包会逐条显示，需评估替换路径。npm 中危及以上问题会使检查失败。
- GPUI 0.2.2 的测试功能依赖 git2 0.20.4。仅允许该版本的 [RUSTSEC-2026-0183](https://rustsec.org/advisories/RUSTSEC-2026-0183.html)、[RUSTSEC-2026-0184](https://rustsec.org/advisories/RUSTSEC-2026-0184.html) 和 [RUSTSEC-2026-0706](https://rustsec.org/advisories/RUSTSEC-2026-0706.html) 测试依赖提示。`gpui_util` 仅调用 `Repository::init` 初始化临时仓库，未使用新公告涉及的 `DiffBinaryFile::data`。脚本同时检查 Apple Silicon macOS、x64 Linux 和 x64 Windows MSVC 的常规与构建依赖，发现 git2 即失败。升级 GPUI 时请复查此例外。
- 更新 Cargo.lock 后，运行 `node scripts/check-dependencies.mjs --print-inventory` 查看清单。检查每个新增包的来源和许可，同步更新 THIRD_PARTY.md 的行数与内容。
- 同步服务的安装和回归使用 `npm ci --ignore-scripts`。更新 Wrangler 时请同时评估其间接依赖、完整性哈希和本地双设备测试结果。

## 源码发布前

检查暂存清单、作者邮箱、全部可达历史和图片元数据。可在干净的本地副本运行以下命令。Gitleaks 无法检查图片中的文字，所有截图都需要人工确认。

```sh
git status --short
git ls-files
gitleaks git --redact=100 --log-opts="--all" .
gitleaks dir --redact=100 .
```

部署时仅编辑被 Git 忽略的 `wrangler.local.jsonc`。不要把部署 ID、个人 Worker 地址或邀请写入公共模板。
