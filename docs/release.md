[Terust](../README.md) · [简体中文](#安装与校验)

# macOS releases

## Install and verify

1. Select an Apple Silicon build from the project's published releases. Check the release notes for the signing status. A file ending in `-adhoc.dmg` is a local preview. macOS may prevent it from opening. Prefer a notarized build or [build from reviewed source](guide.md#installation-and-upgrades). Do not disable Gatekeeper.
2. Download the DMG and `SHA256SUMS` from the same release. In their folder, replace the example filename with the exact one you downloaded. Compare the displayed hash with the line for that file in `SHA256SUMS`. A checksum detects a changed download. It cannot authenticate a publisher on its own.

```sh
dmg='Terust-0.1.0-macOS-arm64.dmg'
shasum -a 256 "$dmg"
cat SHA256SUMS
hdiutil verify "$dmg"
```

3. For a notarized release, run `spctl --assess --type open --context context:primary-signature --verbose "$dmg"`. Stop on a failed check. The local preview is not expected to pass this assessment.
4. Before upgrading, close Terust and its MCP clients. Back up the vault and retain access to the corresponding macOS Keychain. Open the DMG, drag **Terust** to **Applications**, eject the disk and launch the installed app. Check **Settings → Version**. If an agent still points into an old folder, use **Settings → MCP → Check again** and review **Repair**.
5. Moving the app to Trash leaves the vault in place. Older versions may not open a migrated database. For rollback, use the previous app and its matching offline backup. Check sync state before reconnecting.

## Build a release locally

Use the [desktop prerequisites](guide.md), Node.js 24.12 or newer in the 24.x series, Git, and cargo-about 0.9.3. Run from a reviewed source checkout on an Apple Silicon Mac. The release command does not publish or install anything. Only `--notarize` submits binaries to Apple.

```sh
cargo install cargo-about --version 0.9.3 --locked
cargo fetch --locked
node --test scripts/release.test.mjs
node scripts/release.mjs --check
node scripts/release.mjs
```

The command creates `dist/vX.Y.Z/` only after the checks succeed. It refuses to replace an existing version. Move previous output to a separate location before rebuilding. The default local build number is 1. Set `--build 42` to override it. To check a release candidate, pass `--tag vX.Y.Z-rc.1` matching the actual Cargo version.

| File | Purpose |
| --- | --- |
| `Terust-<version>-macOS-arm64[-adhoc].dmg` | Compressed read-only disk image containing the application and Applications link |
| `Terust-<version>-source.tar.gz` | Project sources, lockfiles, tests, build tools and public documentation |
| `Terust-<version>-crates.tar.gz` | Original Cargo registry archives for the Apple Silicon normal and build dependencies, verified against Cargo.lock |
| `THIRD-PARTY-NOTICES.txt` | Target-specific notices, also inside the app bundle |
| `RELEASE-NOTES.md` | Signing status, build number and bilingual release notes |
| `SHA256SUMS` | SHA-256 digests for all five files above |

With all six files in the same folder, run `shasum -a 256 -c SHA256SUMS`. Extract the project archive and follow the README to build the app. Each `.crate` in the companion archive is a gzip-compressed tar of its source. Cargo normally downloads the selected versions itself. The companion archive does not include the compiler, development-only dependencies or npm tooling. Run the packaging script from Git, not an extracted archive.

## Version and review

1. Update `workspace.package.version` in `Cargo.toml`. Use `X.Y.Z` or append `-alpha.N`, `-beta.N` or `-rc.N`. Refresh the lockfile with Cargo, update both languages in CHANGELOG.md and add `releases/vX.Y.Z.md` with the exact first line `# Terust X.Y.Z`. Include the suffix in the tag, filename and heading when applicable. Update migration warnings and the [dependency inventory](../THIRD_PARTY.md).
2. Run the [contribution checks](../CONTRIBUTING.md#verify-a-change), including security checks. Inspect the source archive and notices. Never tag a development tree that contains internal QA material. Check public configuration templates, screenshots and author details. Confirm source and binary match.
3. A manual **Release** workflow run builds a preview artifact with a seven-day retention period. Only pushing a matching version tag on a reviewed commit reachable from `main` triggers creation of a GitHub release draft. Test a local tag with `node scripts/release.mjs --check --tagged --tag v0.1.0`, replacing the example. Tagged runs require a clean checkout, including untracked non-ignored files.
4. CI runs the existing workflow first. The package job uses the workflow run number as CFBundleVersion (1–9999). The numeric version goes in CFBundleShortVersionString. TerustVersion preserves the full Cargo version. The draft job rechecks the tag and asset hashes. Only that job receives repository write access. A duplicate release fails rather than overwriting assets.
5. Review the draft on another Mac, including a fresh install, upgrade, vault access and MCP executable path. Check the five hashes, source archives and preview designation. Preview builds and suffixed versions are marked as prereleases. Stable distribution requires the notarized path below. Publish manually only after review. Keep original release assets and tags immutable.

## Developer ID and notarization

For a local signed release, prepare a **Developer ID Application** identity in Keychain and a valid `xcrun notarytool store-credentials` profile. Set `TERUST_SIGN_IDENTITY` to its certificate fingerprint and `TERUST_NOTARY_PROFILE` to the profile name. Then run `node scripts/release.mjs --notarize`. This signs with hardened runtime and a timestamp, submits the zipped app and signed DMG separately, staples both tickets and checks the mounted app. An error stops the run. See [Apple's notarization guide](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution).

On GitHub, the repository variable `TERUST_RELEASE_MODE` defaults to `preview`. Set it to `notarized` for signed tag builds. Restrict the **macos-signing** environment to audited release tags, require approval where available and protect tag creation. Add these environment secrets privately.

| Name | Value |
| --- | --- |
| `DEVELOPER_ID_P12` | Base64 of a PKCS#12 export containing one Developer ID Application certificate and its private key |
| `DEVELOPER_ID_PASSWORD` | Password for that export |
| `NOTARY_KEY_P8` | Base64 of a team App Store Connect API private key |
| `NOTARY_KEY_ID` and `NOTARY_ISSUER` | Corresponding key ID and issuer UUID |

The hosted job creates a temporary keychain and deletes it on exit. Keep all private files outside the source tree. Never paste certificate material into a workflow file, issue or shell history. A failed signing or notarization step never falls back to a preview.

---

## 安装与校验

当前安装包面向 Apple Silicon Mac。在项目正式发布页核对版本和签名状态，再下载同一版本的 DMG 与 `SHA256SUMS`。名称以 `-adhoc.dmg` 结尾的是未经公证的本地预览包。macOS 可能阻止打开，请优先选择公证版，或[自行从源码构建](guide.zh-CN.md#安装与升级)。不要关闭 Gatekeeper。

按[上方命令](#install-and-verify)替换实际文件名，逐字核对 DMG 的 SHA-256 和镜像完整性。校验值能发现下载损坏，不能单独证明发布者身份。正式版还需通过 Gatekeeper 检查。升级前退出 Terust 和 MCP 客户端，备份 Vault 并保留相应的 macOS 钥匙串。

打开镜像，把 **Terust** 拖入 **Applications**，推出镜像，从“应用程序”启动。在 **Settings → Version** 核对版本。若应用路径发生变化，在 **Settings → MCP → Check again** 确认是否需要修复。移除应用不会清除 Vault。需要回退时请使用旧版应用和对应的升级前备份，检查同步状态后再联网。

## 本地打包与版本发布

1. 使用 Apple Silicon Mac、Rust 1.100.0、Xcode Command Line Tools、Node.js 24.12 和 cargo-about 0.9.3。按[本地构建](#build-a-release-locally)执行。检查成功后产物位于 `dist/v版本号/`，同版本不会覆盖。进入该目录执行 `shasum -a 256 -c SHA256SUMS` 核对全部文件。
2. 版本号由根目录 `Cargo.toml` 的 `workspace.package.version` 决定。用 Cargo 刷新锁文件，更新双语变更记录与 `releases/v版本号.md`，首行使用 `# Terust 版本号`。支持三段数字版本与 `-alpha.N`、`-beta.N`、`-rc.N` 后缀。发布前核对数据库兼容性、依赖许可证和打包清单。
3. 手动运行 Release 工作流只生成保留七天的预览产物。向 GitHub 推送与主分支已审核提交匹配的版本标签才会触发草稿流程。工作区必须干净。检查、构建、挂载及校验均通过后才创建草稿，不会自动公开。预览包和带后缀的版本均标记为预发布。
4. 正式分发前按[签名说明](#developer-id-and-notarization)配置身份和公证凭据。仓库变量 `TERUST_RELEASE_MODE` 默认值为 `preview`。正式标签构建使用 `notarized` 并从受保护的 `macos-signing` 环境读取密钥。公证会将应用与镜像交给 Apple，失败时中止。不得把密钥放入项目。
5. 在另一台 Mac 核对安装、升级、授权及恢复行为，检查 DMG、项目源码、依赖源码、许可文本和发布说明共五份文件的哈希。确认无误后再人工发布草稿。已发布的版本需要修正时，请递增版本号。

[返回中文首页](../README.zh-CN.md) · [English](#macos-releases)
