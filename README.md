<p align="center"><img src="apps/desktop/macos/Terust.png" width="92" alt="Terust app icon"></p>

# Terust

**An SSH and SFTP client for macOS, Windows and Linux with built-in MCP support.**

English · [简体中文](README.zh-CN.md) · [Stable v0.2.6](#install-terust) · [Desktop guide](docs/guide.md) · [Sync](docs/sync.md) · [MCP](docs/mcp.en.md)

Manage hosts, open terminals, transfer files and forward ports in one window. Your vault stays on your computer. No account is required. Encrypted sync and MCP are off by default.

![Two SSH tabs with a service health check and saved snippets alongside the terminal](docs/screenshots/terminal.jpg)

*Screenshots show Terust on macOS with fictional hosts, simulated terminal output and sample tasks.*

## Install Terust

Download your installer and [SHA256SUMS](https://github.com/biaogd/terust/releases/download/v0.2.6/SHA256SUMS) from [Terust v0.2.6](https://github.com/biaogd/terust/releases/tag/v0.2.6). [Verify the download](docs/release.md) before installing.

| Platform | Download | Signing status |
| --- | --- | --- |
| macOS · Apple Silicon | [DMG](https://github.com/biaogd/terust/releases/download/v0.2.6/Terust-0.2.6-macOS-arm64-adhoc.dmg) | Ad hoc signature, no Apple notarization |
| Windows · x64 | [Setup EXE](https://github.com/biaogd/terust/releases/download/v0.2.6/Terust-0.2.6-Windows-x64-Setup.exe) | Unsigned |
| Ubuntu 24.04 · amd64 | [DEB](https://github.com/biaogd/terust/releases/download/v0.2.6/Terust-0.2.6-Linux-amd64.deb) | Unsigned |
| Linux · x86_64, glibc 2.39+ | [tar.gz](https://github.com/biaogd/terust/releases/download/v0.2.6/Terust-0.2.6-Linux-amd64.tar.gz) | Unsigned, [manual installation](docs/release.md#linux-x86_64-archive) |

**Quit Terust and all MCP clients and back up your vault before upgrading.** v0.2.6 migrates older vaults to v32 on first open. v0.2.2 through v0.2.5 already use v32. Builds before v0.2.3 cannot read the newer MCP access levels. To return to v0.2.2-beta.2 or earlier, restore your [pre-upgrade backup](docs/guide.md#installation-and-upgrades).

On v0.1.2 through v0.2.5, open [Settings → Version](docs/guide.md#in-app-updates) to update. On v0.1.1 or earlier, install v0.2.6 manually.

Open **Vaults → Hosts → New host** to add your first server. For a local terminal, press `⌘L` on macOS or `Ctrl+Shift+L` on Windows and Linux. See the [desktop guide](docs/guide.md) for host verification, file transfers and keyboard shortcuts.

## Use an agent over MCP

Open **Settings → MCP** to connect Codex, Claude Code, Cursor or another [MCP client](docs/mcp.en.md). New clients start with an empty host list. Verify a test host’s fingerprint, turn on **Enable host access** and save **Ask Before Changes**. Built-in checks such as `uptime` run automatically. Other commands require approval in Terust. Choose **Read Only** to block them.

Open [Agents](docs/mcp.en.md#grouping-calls-in-agents) beside SFTP to review related operations across hosts. To [upload a local file](docs/mcp.en.md#upload-a-local-file-in-one-call), call `upload_file` once and approve it in Terust.

| Agents → Overview | Agents → Activity |
| --- | --- |
| [![Three MCP clients with Codex checking the API on two hosts](docs/screenshots/agents.jpg)](docs/screenshots/agents.jpg) | [![Expanded worker check showing exit code 3 on api-west](docs/screenshots/activity.jpg)](docs/screenshots/activity.jpg) |
| See connected clients, running tasks and issues to review. | Expand a task to see results and timings for each host. |

Agents use separate SSH sessions. No open terminal tab is required. Terust defaults to stdio and offers [local HTTP](docs/mcp.en.md#optional-local-http) while Desktop is running. To retain future commands and output, enable **Settings → Logs → Personal** first.

## Working with servers

| [Hosts](docs/guide.md#connect-to-a-server) | [Port forwarding](docs/guide.md#forward-a-port) |
| --- | --- |
| [![Hosts organized into three groups in dark mode](docs/screenshots/hosts.jpg)](docs/screenshots/hosts.jpg) | [![Editing a local PostgreSQL tunnel in light mode](docs/screenshots/forwarding.jpg)](docs/screenshots/forwarding.jpg) |
| Group connections, import a CSV and reuse keys. | Set up local, remote or dynamic SOCKS forwarding. |

- **[Terminal](docs/guide.md#terminal-and-files)** — Split sessions, search scrollback, open serial devices and choose from 64 color schemes. Click **…** to search tabs when the bar fills up.
- **SFTP** — Browse two panes and resolve name conflicts. Pause, verify and resume individual uploads and downloads while Terust stays open.
- **[Snippets](docs/guide.md#reuse-commands)** — Organize scripts in packages. Paste into the current tab for review or run on selected hosts.
- **[Logs](docs/guide.md#logs-and-troubleshooting)** — Opt in to encrypted local session logs. Bookmark sessions and add comments. Logs stay on this device.
- **[Sync](docs/sync.md)** — Deploy a Cloudflare Worker and D1 database for your personal vault. Terust encrypts data before upload and excludes saved passwords and managed keys by default. Pair devices in **Settings → Sync** and hover over the cloud icon to check sync status. Keep the recovery code separate from your backups.

## Run from source

### macOS

**Development build · Tested on Apple Silicon · Rust 1.100.0 and Xcode Command Line Tools**

From the root of a source checkout, run the following to try Terust with a separate, empty vault.

```sh
TERUST_DATA_DIR="$(mktemp -d)" cargo run --locked -p terust
```

Press **⌘L** for a local shell, or choose **Vaults → Hosts → New host**. Use a server you control and verify its fingerprint before trusting it. This trial directory is temporary. For a persistent vault, quit the trial and run `cargo run --locked -p terust` without the override.

The release package includes Docker and Monitor. Manage them under **Settings → Plugins**. To develop a plugin independently, use the [npm SDK and CLI](packages/cli/README.md) with Node.js 20.19+.

To build a locally signed app bundle, install Bun 1.5.0 and Zig 0.16.0, then run these commands from the same directory.

```sh
rustup target add wasm32-unknown-unknown
./scripts/build-app.sh --release
open target/release/Terust.app
```

[Installation, data location and upgrades](docs/guide.md#installation-and-upgrades) · [Changes](CHANGELOG.md)

### Windows

The [Windows installer](docs/release.md#windows-and-ubuntu) adds Terust to the Start menu for the current user. The following tools are only needed to build from source.

Use a 64-bit Windows desktop with the MSVC Rust 1.100.0 toolchain, Visual Studio Build Tools (Desktop development with C++), the Windows SDK and CMake. From the checkout root in PowerShell, run

```powershell
cargo run --locked -p terust
```

Choose **Terminal** on the Hosts toolbar for the local ConPTY shell. The default shell comes from `ComSpec`. The vault lives in `%LOCALAPPDATA%\Terust` and uses DPAPI for the current Windows account. Use sync to move data between machines. SFTP keeps remote Unix permissions separate from Windows file access. Local Unix permission editing is disabled and unsupported Windows filenames are rejected.

### Linux

Ubuntu 24.04 amd64 users can [verify and install the DEB](docs/release.md#windows-and-ubuntu). For releases that include a [Linux x86_64 tar.gz](docs/release.md#linux-x86_64-archive), extract the directory and run `./bin/terust` inside it. The archive requires glibc 2.39 or newer and desktop libraries. To compile from source, follow the steps below.

For Ubuntu 24.04 x86_64, use Rust 1.100.0 and a desktop session with X11 or Wayland and a working Vulkan driver. Install the dependencies below and run Terust as your regular user from the repository root.

```sh
sudo apt-get install build-essential pkg-config cmake libfontconfig1-dev libxkbcommon-x11-dev \
  libwayland-dev libx11-xcb-dev libssl-dev libvulkan-dev mesa-vulkan-drivers \
  fonts-dejavu-core fonts-noto-cjk gnome-keyring xdg-utils
cargo run --locked -p terust
```

Open **Terminal** from the Hosts toolbar. Use a regular graphical session with input devices. A headless Wayland compositor without an input seat can cause GPUI to abort at startup.

Unlock the default Secret Service collection before saving credentials or pairing sync. Terust stores the vault in `$XDG_DATA_HOME/terust` (normally `~/.local/share/terust`). To move to another device, pair it through sync. The database alone lacks the device key.

### Windows and Linux controls

Click **Settings** in the tab bar or press `Ctrl+,`. Close Settings with `Ctrl+W`. New users start with **PC hotkeys**. Existing profiles and custom bindings are preserved. To switch profiles or reassign shortcuts, open **Settings → Shortcuts**.

| Action | Default shortcuts |
| --- | --- |
| New window, new tab, local terminal | `Ctrl+Shift+N`, `Ctrl+Shift+T`, `Ctrl+Shift+L` |
| Next, previous, close tab | `Ctrl+Tab`, `Ctrl+Shift+Tab`, `Ctrl+Shift+W` |
| Command palette, jump to | `Ctrl+Shift+K`, `Ctrl+Shift+J` |
| Copy, paste, search in a terminal | `Ctrl+Shift+C`, `Ctrl+Shift+V`, `Ctrl+Shift+F` |
| Increase, decrease, reset terminal font size | `Ctrl+=`, `Ctrl+-`, `Ctrl+0` |

The shell still receives `Ctrl+C`. Text fields use `Ctrl+C` and `Ctrl+V`. The local SFTP pane opens common text files, images and PDFs with the system default app. Change file associations in your system settings.

## Project

Built with Rust and GPUI. See [Contributing](CONTRIBUTING.md) for architecture, tests and development setup. Read [Security](SECURITY.md) before reporting a vulnerability or sharing diagnostics.

[GPL-3.0-only](LICENSE) · [Third-party software and assets](THIRD_PARTY.md)
