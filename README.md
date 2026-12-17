<p align="center"><img src="apps/desktop/macos/Terust.png" width="92" alt="Terust app icon"></p>

# Terust

**An SSH and SFTP client for macOS, Windows and Linux.**

English · [简体中文](README.zh-CN.md) · [Download v0.2.1](#install-terust) · [Desktop guide](docs/guide.md) · [Sync](docs/sync.md) · [MCP](docs/mcp.en.md)

Manage SSH hosts, open terminals, transfer files and forward ports in one window. Terust keeps your vault on your computer and requires no account. You can enable self-hosted encrypted sync or grant an MCP agent access to individual hosts. Both are off by default.

![Two SSH tabs with a service health check and saved snippets alongside the terminal](docs/screenshots/terminal.jpg)

*Terust on macOS. All screenshots use a separate test vault with fictional hosts and simulated terminal output.*

## Install Terust

Download your installer and [SHA256SUMS](https://github.com/biaogd/terust/releases/download/v0.2.1/SHA256SUMS) from [Terust v0.2.1](https://github.com/biaogd/terust/releases/tag/v0.2.1). [Verify the download](docs/release.md) before installing.

| Platform | Download | Signing status |
| --- | --- | --- |
| macOS · Apple Silicon | [DMG](https://github.com/biaogd/terust/releases/download/v0.2.1/Terust-0.2.1-macOS-arm64-adhoc.dmg) | Ad hoc signature, no Apple notarization |
| Windows · x64 | [Setup EXE](https://github.com/biaogd/terust/releases/download/v0.2.1/Terust-0.2.1-Windows-x64-Setup.exe) | Unsigned |
| Ubuntu 24.04 · amd64 | [DEB](https://github.com/biaogd/terust/releases/download/v0.2.1/Terust-0.2.1-Linux-amd64.deb) | Unsigned |
| Linux · x86_64, glibc 2.39+ | [tar.gz](https://github.com/biaogd/terust/releases/download/v0.2.1/Terust-0.2.1-Linux-amd64.tar.gz) | Unsigned, [manual installation](docs/release.md#linux-x86_64-archive) |

**Back up your vault before upgrading.** Terust v0.2.2-beta.1 upgrades the vault to v30. To return to v0.2.1 or earlier after using this build, restore the [pre-upgrade backup](docs/guide.md#installation-and-upgrades).

On v0.1.2 through v0.2.0, open [Settings → Version](docs/guide.md#in-app-updates) to update. On v0.1.1 or earlier, install v0.2.1 manually.

Open **Vaults → Hosts → New host** to add your first server. For a local terminal, press `⌘L` on macOS or `Ctrl+Shift+L` on Windows and Linux. See the [desktop guide](docs/guide.md) for host verification, file transfers and keyboard shortcuts.

## Run from source

### macOS

**Development build · Tested on Apple Silicon · Rust 1.100.0 and Xcode Command Line Tools**

From the root of a source checkout, run the following to try Terust with a separate, empty vault.

```sh
TERUST_DATA_DIR="$(mktemp -d)" cargo run --locked -p terust
```

Press **⌘L** for a local shell, or choose **Vaults → Hosts → New host**. Use a server you control and verify its fingerprint before trusting it. This trial directory is temporary. For a persistent vault, quit the trial and run `cargo run --locked -p terust` without the override.

To build a locally signed app bundle, run these commands from the same directory.

```sh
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

## Working with servers

| [Hosts](docs/guide.md#connect-to-a-server) | [Port forwarding](docs/guide.md#forward-a-port) |
| --- | --- |
| [![Hosts organized into three groups in dark mode](docs/screenshots/hosts.jpg)](docs/screenshots/hosts.jpg) | [![Editing a local PostgreSQL tunnel in light mode](docs/screenshots/forwarding.jpg)](docs/screenshots/forwarding.jpg) |
| Group connections, import a CSV and reuse keys. | Set up local, remote or dynamic SOCKS forwarding. |

- **Terminal** — Search scrollback, split sessions, open serial devices and choose from 64 color schemes.
- **SFTP** — Browse two locations side by side, copy selections and resolve filename conflicts.
- **[Snippets](docs/guide.md#reuse-commands)** — Keep scripts in packages. Paste into the current tab for review or run on selected hosts.
- **Logs** — Opt in to encrypted local output, bookmarks and comments. Logs stay on this device.

## Optional integrations

**[Sync your devices](docs/sync.md)** with one Cloudflare Worker and D1 database per personal vault. The desktop encrypts data before upload. Saved passwords and managed keys are excluded by default. Keep the recovery code separate from your backups.

**[Connect an agent](docs/mcp.en.md)** in **Settings → MCP**. Choose Codex, Claude Code, Cursor or manual setup. stdio remains the default. Multiple agents can also share an optional local HTTP listener while Desktop is running. Each client starts with zero host grants. Review commands in Desktop and inspect results in **Agents → Activity** (v0.2.2-beta.1) or **Vaults → Agent Activity** (v0.2.1).

## Project

Built with Rust and GPUI. See [Contributing](CONTRIBUTING.md) for architecture, tests and development setup. Read [Security](SECURITY.md) before reporting a vulnerability or sharing diagnostics.

[GPL-3.0-only](LICENSE) · [Third-party software and assets](THIRD_PARTY.md)
