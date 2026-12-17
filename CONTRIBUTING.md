[Terust](README.md) · English · [简体中文](#中文贡献指南)

# Contributing

Start with a small, reproducible change. For bugs, include your operating system version, CPU architecture, Terust revision, the steps you took and the expected and observed results. For a new workflow, describe the problem and the proposed interaction before starting a large change. Follow [Security](SECURITY.md) for private reports.

## Set up a checkout

Use Rust 1.100.0 with Xcode Command Line Tools on Apple Silicon macOS or follow the [Windows](README.md#windows) or [Linux](README.md#linux) build instructions. Node.js 24 and npm are needed for Worker tests. Run commands from the checkout root. The first command opens a separate test vault in a POSIX shell.

```sh
TERUST_DATA_DIR="$(mktemp -d)" cargo run --locked -p terust
```

Quit the trial before running integration tests. Use disposable hosts and data. The data directory override does not change your shell history, SSH files or other apps' MCP configuration.

## Where changes belong

| Area | Source location |
| --- | --- |
| Desktop UI, keyboard handling and macOS menus | `apps/desktop/src` |
| Data and invitation paths, desktop locking, Keychain, Secret Service and DPAPI | `crates/platform` |
| Domain types, local storage, imports and migrations | `crates/model`, `crates/vault`, `crates/import` |
| Terminal, session transport and file transfers | `crates/terminal`, `crates/session`, `crates/pty`, `crates/ssh` |
| Agent tools, policy and execution | `crates/mcp`, `crates/automation` |
| Encrypted sync and storage backend | `crates/sync`, `sync-server/cloudflare` |

The repository's architecture notes in `docs/architecture.md` are in Chinese. Keep old vault fixtures working when changing storage. Check both PTY and SSH consumers when changing session events. Include a regression test for the behavior that changed.

## Platform checks

CI runs security checks on every change. Clippy and tests run separately on each platform, alongside a macOS bundle check. Only pushes to `main` save Rust dependency caches. The job type, runner platform, toolchain and dependencies determine which cache can be reused.

Edits confined to existing guides and README files skip Rust builds. Worker edits run all three desktop test jobs. The rules live in `scripts/ci-matrix.mjs`. Use **Actions → CI → Run workflow** to run the full matrix on demand. Tag releases always run the full matrix.

In `biaogd/terust`, macOS checks for pushes to `main`, manual runs on `main` and release tags use an Apple Silicon runner labelled `self-hosted`, `macOS`, `ARM64`. Pull requests, forks and manual checks on other refs use GitHub-hosted runners. See [runner setup and fallback](docs/release.md#macos-runner) for operational details.

The release includes installers for Apple Silicon macOS, Windows x64 and Ubuntu 24.04 amd64. On Windows use PowerShell 7 and Git Bash in a disposable desktop environment. The startup check opens a temporary vault and closes its own window. The integration tests use loopback SSH, ConPTY, named pipes and DPAPI.

```powershell
cargo build --locked -p terust
./scripts/test-windows.ps1
bash scripts/test-workspace.sh --workspace
npm ci --prefix sync-server/cloudflare --ignore-scripts
$env:TERUST_TEST_DISK_SYNC = '1'
node sync-server/cloudflare/test.mjs
Remove-Item Env:TERUST_TEST_DISK_SYNC
```

On Ubuntu 24.04, install the additional test dependencies from the Linux job in that workflow in a disposable environment. Run as an ordinary user with access to `/usr/sbin/sshd`. The tests start their own loopback listeners. The script runs the workspace tests, launches the desktop in Xvfb and uses an isolated D-Bus session and temporary GNOME keyring to exercise credentials and two-device sync on disk.

```sh
cargo build --locked -p terust
npm ci --prefix sync-server/cloudflare --ignore-scripts
bash scripts/test-linux.sh
```

Keep the invitation paths in `sync-server/cloudflare/setup-path.mjs` and `crates/platform/src/paths.rs` aligned. Run `node --test scripts/release.test.mjs` and `cargo test --locked -p terust-platform -p terust-vault` when changing them.

## Verify a change

For macOS, run the following checks. See the [release guide](docs/release.md) for tag checks, installer builds, signing and draft review.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
bash scripts/test-workspace.sh --workspace
npm ci --prefix sync-server/cloudflare --ignore-scripts
node sync-server/cloudflare/test.mjs
./scripts/build-app.sh
codesign --verify --strict target/Terust.app
```

The macOS tests launch temporary loopback SSH servers. The Worker test runs a disposable local D1 instance and explicitly runs the two-device test that Cargo skips by default. It does not require Cloudflare credentials. For dependency changes, also run the [dependency checks](SECURITY.md#dependency-checks) and review the license inventory.

## Submit a pull request

- Explain the user-visible effect, tests run and remaining limitations. Document any migration or sync compatibility impact.
- Update both README languages and relevant guides. The [desktop guide](docs/guide.md) contains the examples used in screenshots. Use synthetic data and inspect both pixels and metadata.
- Keep private data, credentials, third-party screenshots and build output out of the diff. Confirm the terms for any new assets. Terust's original code is licensed under [GPL-3.0-only](LICENSE).

**Check for Update** queries the public GitHub stable release. Local development builds default to manual checks. Distribution builds check daily unless disabled in the update window. For version-only testing, set `TERUST_UPDATE_URL` at build time or launch time to an HTTPS endpoint returning `{"tag_name":"v0.1.0"}`. A custom feed cannot provide an installer. See [update signing](docs/release.md#desktop-update-signing).

## 中文贡献指南

CI 保留每次安全检查，各平台的 Clippy、测试和 macOS 应用打包并行执行。只有推送到 `main` 才写入 Rust 依赖缓存。仅修改已有指南或 README 时跳过 Rust 构建，修改 Worker 时运行三个桌面平台的测试。可通过 **Actions → CI → Run workflow** 手动跑全量检查。标签发布始终跑全量检查。

版本标签、三平台安装包构建、签名与草稿审核见[发布指南](docs/release.md#安装与校验)。

从一个可复现的问题开始。请写明操作系统版本、处理器架构、Terust 版本或提交号、操作步骤、预期与实际结果。较大的交互调整建议先说明使用场景。安全问题请按[安全说明](SECURITY.md#安全说明)私下报告。

1. 在 Apple Silicon Mac 上安装 Xcode Command Line Tools 和 Rust 1.100.0，或按 [Windows](README.zh-CN.md#windows) 和 [Linux](README.zh-CN.md#linux) 构建步骤准备相应环境。执行[试用命令](#set-up-a-checkout)创建独立 Vault。这个变量不会隔离其他应用的 MCP 配置、SSH 文件或终端历史。
2. 根据源码中的 `docs/architecture.md` 选择相应的 crate。存储变更用旧 Vault 样本验证，会话事件变更同时检查 PTY、SSH 和桌面消费者。为修复补充回归测试。
3. 退出试用版后执行 [macOS 验证命令](#verify-a-change)或[其他平台检查](#platform-checks)。Ubuntu 24.04 请在临时环境中按 CI 安装测试依赖，以普通用户运行脚本。脚本使用虚拟显示器、独立密钥环和回环 SSH 服务。同步测试使用 Node.js 24、npm、临时 Worker 和 D1，不需要真实云账号。依赖变化还要执行[依赖审计](SECURITY.md#依赖审计)并核对许可清单。
4. 提交合并请求时说明影响、测试结果、已知限制及迁移要求。同步更新中英文文档。截图使用虚构数据，检查画面与元数据。不要提交构建产物、第三方产品截图、密钥、邀请或个人配置。

**Check for Update** 查询 GitHub 的最新正式版。开发版默认手动检查，分发版默认每天检查，可在更新窗口关闭。构建或启动时可设置 `TERUST_UPDATE_URL`，让它指向返回 `{"tag_name":"v0.1.0"}` 的 HTTPS 测试地址。自定义地址只能检查版本，不能提供安装包。详见[更新签名](docs/release.md#桌面更新签名)。
