<p align="center"><img src="apps/desktop/macos/Terust.png" width="92" alt="Terust app icon"></p>

# Terust

**An SSH client for macOS with a local vault, self-hosted sync and built-in MCP.**

English · [简体中文](README.zh-CN.md) · [Desktop guide](docs/guide.md) · [Sync](docs/sync.md) · [MCP](docs/mcp.en.md)

Open a terminal, move files over SFTP and forward ports from one window. Terust stores your connections on your Mac. You can use it without an account or a server of your own. Sync and agent access start off.

![Two SSH tabs with a service health check and saved snippets alongside the terminal](docs/screenshots/terminal.jpg)

*Terust on macOS. All screenshots use a separate test vault with fictional hosts and simulated terminal output.*

## Install on macOS

Download the Apple Silicon DMG and `SHA256SUMS` from [Terust v0.1.0](https://github.com/biaogd/terust/releases/tag/v0.1.0). Follow the [installation checklist](docs/release.md#install-and-verify) before opening the image. This preview uses an ad hoc signature and has no Apple notarization. If macOS blocks it, you can build from source below.

## Run from source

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

## Working with servers

| [Hosts](docs/guide.md#connect-to-a-server) | [Port forwarding](docs/guide.md#forward-a-port) |
| --- | --- |
| [![Hosts organized into three groups in dark mode](docs/screenshots/hosts.jpg)](docs/screenshots/hosts.jpg) | [![Editing a local PostgreSQL tunnel in light mode](docs/screenshots/forwarding.jpg)](docs/screenshots/forwarding.jpg) |
| Group connections, import a CSV and reuse keys. | Set up local, remote or dynamic SOCKS forwarding. |

- **Terminal** — Search scrollback, split sessions, open serial devices and choose from 64 color schemes.
- **SFTP** — Browse two locations side by side, copy selections and resolve filename conflicts.
- **[Snippets](docs/guide.md#reuse-commands)** — Keep scripts in packages. Paste into the current tab for review or run on selected hosts.
- **Logs** — Opt in to encrypted local output, bookmarks and comments. Logs stay on this Mac.

## Optional integrations

**[Sync your Macs](docs/sync.md)** with one Cloudflare Worker and D1 database per personal vault. The desktop encrypts data before upload. Saved passwords and managed keys are excluded by default. Keep the recovery code separate from your backups.

**[Connect an agent](docs/mcp.en.md)** through a local MCP process. Use **Settings → MCP → Connect Codex** or configure another stdio client. Each client starts with zero host grants. Review commands in Desktop and inspect results in **Agent Activity**.

## Project

Built with Rust and GPUI. See [Contributing](CONTRIBUTING.md) for architecture, tests and development setup. Read [Security](SECURITY.md) before reporting a vulnerability or sharing diagnostics.

[GPL-3.0-only](LICENSE) · [Third-party software and assets](THIRD_PARTY.md)
