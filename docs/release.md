[Terust](../README.md) · [简体中文](#安装与校验)

# Desktop releases

Download the installers and `SHA256SUMS` from [GitHub Releases](https://github.com/biaogd/terust/releases/latest). On v0.1.1 or earlier, install the latest version manually. Starting with v0.1.2, the desktop client can [verify signed updates](guide.md#in-app-updates).

## macOS releases

### Install and verify

1. Select an Apple Silicon build from the project's published releases. Check the release notes for the signing status. A file ending in `-adhoc.dmg` uses an ad hoc signature without Apple notarization. macOS may prevent it from opening. Prefer a notarized build or [build from reviewed source](guide.md#installation-and-upgrades). Do not disable Gatekeeper.
2. Download the DMG and `SHA256SUMS` from the same release. In their folder, replace the example filename with the exact one you downloaded. Compare the displayed hash with the line for that file in `SHA256SUMS`. A checksum detects a changed download. It cannot authenticate a publisher on its own.

```sh
dmg='Terust-0.2.1-macOS-arm64-adhoc.dmg'
shasum -a 256 "$dmg"
cat SHA256SUMS
hdiutil verify "$dmg"
```

3. For a notarized release, run `spctl --assess --type open --context context:primary-signature --verbose "$dmg"`. Stop on a failed check. An ad hoc build is not expected to pass this assessment.
4. Before upgrading, close Terust and its MCP clients. Back up the vault and retain access to the corresponding macOS Keychain. Open the DMG, drag **Terust** to **Applications**, eject the disk and launch the installed app. Check **Settings → Version**. If an agent still points into an old folder, use **Settings → MCP → Check again** and review **Repair**.
5. Moving the app to Trash leaves the vault in place. Older versions may not open a migrated database. For rollback, use the previous app and its matching offline backup. Check sync state before reconnecting.

## Windows and Ubuntu

Windows and Ubuntu packages are unsigned, including when the DMG is notarized. Replace `VERSION` with the version in the downloaded names and compare the hash with `SHA256SUMS` before installation. Stop if it differs or if you cannot verify the source. Close Desktop and MCP clients and back up the vault before replacing a build.

**Windows x64.** In PowerShell run `Get-FileHash .\Terust-VERSION-Windows-x64-Setup.exe -Algorithm SHA256`. Run the verified installer as your normal user. The Start menu entry launches `%LOCALAPPDATA%\Programs\Terust\bin\terust.exe`. Use Installed apps to uninstall. The vault stays in `%LOCALAPPDATA%\Terust`.

**Ubuntu 24.04 amd64.** Run `sha256sum Terust-VERSION-Linux-amd64.deb`, then `sudo apt install ./Terust-VERSION-Linux-amd64.deb`. Open Terust from the application menu or run `terust`. Use `sudo apt remove terust` to uninstall. The vault stays under `$XDG_DATA_HOME/terust` or `~/.local/share/terust`. Use a desktop session with Vulkan and an unlocked Secret Service.

After a move, verify the path in **Settings → MCP**. Uninstalling does not remove agent configuration. Keep access to your original Windows account or Linux keyring. A database backup alone cannot decrypt stored credentials.

### Linux x86_64 archive

For releases with `Terust-VERSION-Linux-amd64.tar.gz`, replace VERSION with the release number. Compare the SHA-256 with the matching entry in `SHA256SUMS` before extracting into a fresh directory.

```sh
sha256sum Terust-VERSION-Linux-amd64.tar.gz
tar -xzf Terust-VERSION-Linux-amd64.tar.gz
cd Terust-VERSION-Linux-amd64
./bin/terust
```

Run as a regular user. Keep `bin` and `Resources` together. The binary targets glibc 2.39+ on x86_64. It uses the system's X11 or Wayland, XCB, xkbcommon, Vulkan driver, fonts, xdg-utils and Secret Service. Check for missing libraries with `ldd ./bin/terust` after verifying the download. Older glibc or musl systems need a compatible build.

The archive uses the same vault and keyring as the DEB. Close Desktop and its MCP clients before switching. For manual upgrades, extract the next archive into a new folder and check the executable path in Settings → MCP. The in-app Linux installer handles DEB files only.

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
| `Terust-<version>-crates.tar.gz` | Original Cargo registry archives covering normal and build dependencies for all three targets, verified against Cargo.lock |
| `THIRD-PARTY-NOTICES.txt` | Shared notices, also installed with each application |
| `RELEASE-NOTES.md` | Signing status, build number and bilingual release notes |
| `SHA256SUMS` | SHA-256 digests for all five files above |

With all six files in the same folder, run `shasum -a 256 -c SHA256SUMS`. Extract the project archive and follow the README to build the app. Each `.crate` in the companion archive is a gzip-compressed tar of its source. Cargo normally downloads the selected versions itself. The companion archive does not include the compiler, development-only dependencies or npm tooling. Run the packaging script from Git, not an extracted archive.

For a three-platform build, prefer the manual workflow. It runs `node scripts/release.mjs --sources-only` on Apple Silicon and shares `dist/prepared/` with native runners on the same revision. The source archive and its checksum are common to all packages. Each runner verifies the crate archive against its own Cargo build graph.

To rebuild a native installer separately, use a clean checkout of that revision with the prepared directory, Node.js 24, the [desktop build dependencies](../README.md#windows) and `cargo fetch --locked`. Use the actual tag instead of `vX.Y.Z`.

- Windows requires PowerShell 7.4+, LLVM (`clang-cl`), ImageMagick 7, Inno Setup 6.3+ and the Windows SDK. Run `./scripts/package-windows.ps1 -Tag vX.Y.Z`. Output goes to `dist/win32/`.
- Ubuntu requires ImageMagick, desktop-file-utils and dpkg-dev. Run `bash scripts/package-linux.sh vX.Y.Z`. This builds the DEB and x86_64 tar.gz from one Cargo build in `dist/linux/`. The archive step uses GNU tar and binutils. Prerelease suffixes use `~` inside the package version so they sort before the final version.

Local packaging leaves the system installation alone. Hosted runners exercise installation, reinstallation and removal with isolated vaults. The combined artifact adds the Setup EXE, DEB and Linux archive to the five Mac build assets and generates a new `SHA256SUMS`.

## macOS runner

The upstream workflows select `self-hosted`, `macOS`, `ARM64` together for CI on `main`, release tags and manual runs on `main`. Release uses the same pool for source preparation and ad hoc DMGs. Developer ID signing and notarization always use a fresh GitHub-hosted Mac. Pull requests and other branches stay on GitHub-hosted runners.

Use an isolated runner with Xcode Command Line Tools, Git and rustup. Keep personal data and signing keys off the machine. Review changes to workflows before approving fork runs. Workflow conditions alone cannot isolate a machine from changes to the workflow itself. See [GitHub's security guidance](https://docs.github.com/en/actions/reference/security/secure-use#hardening-for-self-hosted-runners).

If the Mac is offline, jobs wait in the queue. To use GitHub-hosted Macs for new runs, set the repository **Actions variable** `TERUST_MACOS_RUNNER` to `github-hosted`. Remove the variable when the runner is available again.

## Version and review

1. Update `workspace.package.version` in `Cargo.toml`. Use `X.Y.Z` or append `-alpha.N`, `-beta.N` or `-rc.N`. Refresh the lockfile with Cargo, update both languages in CHANGELOG.md and add `releases/vX.Y.Z.md` with the exact first line `# Terust X.Y.Z`. Include the suffix in the tag, filename and heading when applicable. Update migration warnings and the [dependency inventory](../THIRD_PARTY.md).
2. Run the [contribution checks](../CONTRIBUTING.md#verify-a-change), including security checks. Inspect the source archive and notices. Never tag a development tree that contains internal QA material. Check public configuration templates, screenshots and author details. Confirm source and binary match.
3. A manual **Release** workflow run builds a preview artifact with a seven-day retention period. Only pushing a matching version tag on a reviewed commit reachable from `main` triggers creation of a GitHub release draft. Test a local tag with `node scripts/release.mjs --check --tagged --tag v0.1.0`, replacing the example. Tagged runs require a clean checkout, including untracked non-ignored files.
4. Native installers and CI run in parallel after source preparation. The macOS package waits for CI. The package job uses the workflow run number as CFBundleVersion (1–9999). The numeric version goes in CFBundleShortVersionString. TerustVersion preserves the full Cargo version. The draft job rechecks the tag and asset hashes. Only that job receives repository write access. A duplicate release fails rather than overwriting assets.
5. Review the draft on all three systems, including a fresh install, upgrade, vault access and MCP executable path. Check the eight hashes, source archives and preview designation. Preview builds and suffixed versions are marked as prereleases. Use the notarized path below for Apple-verified distribution. Publish manually only after review. Keep original release assets and tags immutable.

## Desktop update signing

After assembly the tag workflow rechecks the eight files against `SHA256SUMS`. The `update-signing` environment supplies an Ed25519 PKCS#8 PEM as `TERUST_UPDATE_SIGNING_KEY` to that step alone. Restrict the environment to reviewed `v*` tags, protect tag creation and keep a secure offline backup of the private key. The raw 32-byte verification key is pinned as 64 hex digits in `scripts/update-public.hex`. Changing it without a migration prevents existing clients from validating updates. Forks must set their own release URLs and key before distribution.

The draft includes `update.json` and its detached binary `update.sig`. The signature covers the exact JSON bytes. The manifest includes the application ID, version and notes, plus the name, byte length and SHA-256 of each installer and the Linux archive. A missing or mismatched signing key stops draft creation. Manual previews skip both signing and draft creation. Keep previews marked as prereleases until you decide to promote a stable version to **Latest**. The update signature is independent of OS signing and Apple notarization.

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

请从 [GitHub Releases](https://github.com/biaogd/terust/releases/latest) 下载安装包和 `SHA256SUMS`。v0.1.1 及更早版本请手动安装最新版。从 v0.1.2 起可在[应用内检查更新并验证签名](guide.zh-CN.md#应用内更新)。

DMG 面向 Apple Silicon Mac。在项目正式发布页核对版本和签名状态，再下载同一版本的 DMG 与 `SHA256SUMS`。名称以 `-adhoc.dmg` 结尾的安装包采用临时签名，未经 Apple 公证。macOS 可能阻止打开，请优先选择公证版，或[自行从源码构建](guide.zh-CN.md#安装与升级)。不要关闭 Gatekeeper。

按[上方命令](#install-and-verify)替换实际文件名，逐字核对 DMG 的 SHA-256 和镜像完整性。校验值能发现下载损坏，不能单独证明发布者身份。正式版还需通过 Gatekeeper 检查。升级前退出 Terust 和 MCP 客户端，备份 Vault 并保留相应的 macOS 钥匙串。

打开镜像，把 **Terust** 拖入 **Applications**，推出镜像，从“应用程序”启动。在 **Settings → Version** 核对版本。若应用路径发生变化，在 **Settings → MCP → Check again** 确认是否需要修复。移除应用不会清除 Vault。需要回退时请使用旧版应用和对应的升级前备份，检查同步状态后再联网。

## Windows 与 Ubuntu

Windows 和 Ubuntu 安装包均未签名。将下列命令中的 VERSION 替换为实际版本，与同包的 `SHA256SUMS` 核对，来源不明或摘要不一致时停止安装。升级前请退出桌面端和 MCP 客户端并备份 Vault。

- Windows x64 在 PowerShell 运行 `Get-FileHash .\Terust-VERSION-Windows-x64-Setup.exe -Algorithm SHA256`。以当前用户运行安装包，通过开始菜单打开。安装目录为 `%LOCALAPPDATA%\Programs\Terust`，从“已安装的应用”卸载后保留 `%LOCALAPPDATA%\Terust`。
- Ubuntu 24.04 amd64 运行 `sha256sum Terust-VERSION-Linux-amd64.deb`，核对后运行 `sudo apt install ./Terust-VERSION-Linux-amd64.deb`。在应用菜单打开或运行 `terust`。用 `sudo apt remove terust` 卸载，保留 `$XDG_DATA_HOME/terust` 或 `~/.local/share/terust`。

移动程序后检查 **Settings → MCP** 的路径。卸载保留已有代理配置。恢复凭据还需要原 Windows 账户或 Linux 密钥环。跨平台打包前请查看[原生构建工具和步骤](#build-a-release-locally)。

### Linux x86_64 通用包

如发布页提供 `Terust-VERSION-Linux-amd64.tar.gz`，把[上方命令](#linux-x86_64-archive)的 VERSION 替换成版本号。先对照 `SHA256SUMS` 核验，再解压到新目录，用普通用户运行 `./bin/terust`。保留 `bin` 和 `Resources` 的相对位置，无需安装 DEB。

要求 x86_64、glibc 2.39 或更高版本、X11 或 Wayland、XCB、xkbcommon、Vulkan 驱动、字体、xdg-utils 和已解锁的 Secret Service。校验后可用 `ldd ./bin/terust` 检查缺少的动态库。旧版 glibc 或 musl 系统需要另行构建适配版本。

通用包与 DEB 共用本机 Vault 和密钥环。切换前先退出桌面端和 MCP 客户端。应用内安装仅支持 DEB，通用包请手动解压新版到新目录，并在 Settings → MCP 核对可执行文件路径。

## 桌面更新签名

标签工作流核对八份文件的摘要后，在 `update-signing` 环境使用 `TERUST_UPDATE_SIGNING_KEY` 对 `update.json` 的原始字节签名，生成独立二进制签名 `update.sig`。清单包含应用标识、版本、说明和三个安装包及 Linux 通用包的文件名、大小及 SHA-256。签名密钥缺失或与 `scripts/update-public.hex` 中的公钥不匹配会阻止创建草稿。手动预演不会读取签名密钥或创建草稿。

限制签名环境只能由已审核的 `v*` 标签使用，保护标签创建权限，离线备份 Ed25519 PKCS#8 PEM 私钥。不要直接更换公钥，否则已安装客户端将无法验证更新。分叉项目应在分发前改用自己的发布地址和密钥。预发布版本不进入稳定更新通道。应用内更新签名独立于系统代码签名和 Apple 公证。

## 本地打包与版本发布

上游仓库的 `main` 推送、在 `main` 手动运行的工作流和版本标签构建使用带有 `self-hosted`、`macOS`、`ARM64` 三个标签的隔离机器。PR、其他分支和 Apple 公证签名打包使用 GitHub 托管机器。自托管机器需要 Xcode Command Line Tools、Git 和 rustup。请隔离个人数据和签名密钥，批准外部 PR 运行前检查工作流改动。机器离线时任务会排队，可在仓库 Actions 变量中设置 `TERUST_MACOS_RUNNER=github-hosted`，让新运行切回托管机器。恢复后删除该变量。

1. 使用 Apple Silicon Mac、Rust 1.100.0、Xcode Command Line Tools、Node.js 24.12 和 cargo-about 0.9.3。按[本地构建](#build-a-release-locally)执行。检查成功后产物位于 `dist/v版本号/`，同版本不会覆盖。进入该目录执行 `shasum -a 256 -c SHA256SUMS` 核对全部文件。
2. 版本号由根目录 `Cargo.toml` 的 `workspace.package.version` 决定。用 Cargo 刷新锁文件，更新双语变更记录与 `releases/v版本号.md`，首行使用 `# Terust 版本号`。支持三段数字版本与 `-alpha.N`、`-beta.N`、`-rc.N` 后缀。发布前核对数据库兼容性、依赖许可证和打包清单。
3. 手动运行 Release 工作流只生成保留七天的预览产物。向 GitHub 推送与主分支已审核提交匹配的版本标签才会触发草稿流程。工作区必须干净。检查、构建、挂载及校验均通过后才创建草稿，不会自动公开。预览包和带后缀的版本均标记为预发布。
4. 需要 Apple 公证时，按[签名说明](#developer-id-and-notarization)配置身份和公证凭据。仓库变量 `TERUST_RELEASE_MODE` 默认值为 `preview`。公证标签构建使用 `notarized` 并从受保护的 `macos-signing` 环境读取密钥。公证会将应用与镜像交给 Apple，失败时中止。不得把密钥放入项目。
5. 在三平台分别核对安装、升级、授权及恢复行为，检查 DMG、Windows 安装包、DEB、Linux 通用包、项目源码、依赖源码、许可文本和发布说明共八份文件的哈希。确认无误后再人工发布草稿。已发布的版本需要修正时，请递增版本号。

[返回中文首页](../README.zh-CN.md) · [English](#macos-releases)
