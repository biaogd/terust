[Terust](../README.md) · English · [简体中文](guide.zh-CN.md)

# Desktop guide

A **Vault** is the set of hosts, keys, snippets and other records Terust opens together. Start with an empty one to explore the UI. The examples use fictitious hosts. Replace them with systems you manage.

Screenshots show the macOS development build with sample data. Open **Vaults → Agent Activity** in stable v0.2.1 or **Agents** in the development build to review agent calls.

## Installation and upgrades

Choose an installer from [GitHub Releases](https://github.com/biaogd/terust/releases/latest) and [check its SHA-256 digest](release.md) before opening it. The Windows and Ubuntu installers are unsigned. The macOS DMG uses an ad hoc signature and has no Apple notarization.

| Platform | Installation | Default vault directory |
| --- | --- | --- |
| macOS · Apple Silicon | Drag Terust to Applications | `~/Library/Application Support/Terust` |
| Windows · x64 | Run Setup and open Terust from Start | `%LOCALAPPDATA%\Terust` |
| Ubuntu 24.04 · amd64 | [Install the DEB with apt](release.md#windows-and-ubuntu) | `$XDG_DATA_HOME/terust` or `~/.local/share/terust` |

**Before upgrading**, quit Terust and its MCP clients. Back up the entire vault directory, including `vault.sqlite3`. Retain access to macOS Keychain, your Windows account (DPAPI) or your Linux Secret Service keyring. The database alone cannot restore saved credentials.

Terust v0.2.2-beta.1 migrates the vault to v30 on first open, including when started through MCP or the CLI. Terust v0.2.1 and earlier cannot open a v30 database. Keep the backup for rollback and upgrade all paired clients before using newer record types. Only one Desktop process can open the same vault at a time. A different `TERUST_DATA_DIR` selects another directory. It does not isolate your shell or agent configuration.

### In-app updates

Users of the original v0.1.1 installers must upgrade manually once to a build containing the updater. Click **Settings → Version** or **Terust → Check for Update** on macOS. Packaged builds check the public GitHub Releases API for stable versions about once a day. You can disable this in the update window. Checks send no vault data or account credentials. GitHub receives a normal HTTPS request, including your IP address.

**Update** in the tab bar opens the release notes. **Later** dismisses the window. **Skip This Version** hides that version’s reminder while manual checks stay available. **Download** verifies the signed manifest, size and SHA-256. You can cancel a download. A release without signed metadata is available for manual review only.

Save your work and stop transfers and MCP clients before confirming. On macOS the app must be in `/Applications`. The updater swaps the app, keeps the previous bundle in a hidden `.terust-update-*` directory beside it and reopens Terust. On Windows finish the current-user setup wizard. On Ubuntu confirm the DEB in the desktop package installer and open Terust again. If your desktop does not handle DEBs, use the [manual apt instructions](release.md#windows-and-ubuntu).

### Optional source build on macOS

For [Windows](../README.md#windows) and [Linux](../README.md#linux), follow the native build instructions. On Apple Silicon, use Rust 1.100.0 and Xcode Command Line Tools. GPUI compiles Metal shaders at runtime. Node.js is only needed for the optional Worker tooling and some development checks.

Run these commands at the root of your source checkout.

```sh
xcode-select -p
rustc --version
cargo --version
./scripts/build-app.sh --release
open target/release/Terust.app
```

If the first check fails, install the command line tools with `xcode-select --install`. If Cargo is missing, install [Rust with rustup](https://rustup.rs/). The script signs the local build ad hoc. You can move the built app to Applications before setting up MCP. Moving it later requires repairing the command path in your agent.

| Goal | Command |
| --- | --- |
| Run a temporary vault | `TERUST_DATA_DIR="$(mktemp -d)" cargo run --locked -p terust` |
| Run your normal vault | `cargo run --locked -p terust` |
| Make a debug app | `./scripts/build-app.sh` then `open target/Terust.app` |

## Connect to a server

1. Open **Vaults → Hosts → New host**. Enter the hostname or IP address, username and a short label. A blank SSH port inherits the group setting or falls back to 22.
2. Choose a key or use password authentication. For a managed key, go to **Vaults → Keychain → New key** and use **Import from key file**, or choose **Generate key** from the menu. Generating a key locally does not install its public key on the server.
3. Close the completed host drawer to save. Double-click the card. Compare the SSH fingerprint against a trusted source, such as the server console, before choosing **Add and continue**. Enter any requested password or passphrase.
4. Select the card and press **E** to edit. For a one-off connection, enter `ssh demo@api-east.example.com` in the Hosts search field and choose **Connect**.

![Hosts, groups and the quick-connect field](screenshots/hosts.jpg)

**Changed fingerprint?** Stop and confirm the change independently. **Vaults → Known Hosts** lets you search with ⌘F (Ctrl+F on Windows and Linux), remove a verified obsolete pin, or convert an endpoint into a host without credentials. Removing a pin prompts again next time. Importing an OpenSSH `known_hosts` file creates trust records, so use a trusted file. Hashed names, patterns, revoked or CA entries and ambiguous keys are skipped.

### When an SSH connection drops

If the system reports a lost network path, the terminal shows **Network unavailable** and pauses input. On a network change Terust probes the existing SSH connection. A responsive session stays open. If the network still appears available but the server stops replying, SSH checks every five seconds and normally detects the loss within about 20 seconds.

With **Settings → Terminal → Autoreconnect** enabled, an interrupted shell gets one new connection attempt in the same tab once a route is available. The screen history stays visible. A new shell cannot restore remote process state. Terust does not resend previous commands or snippets. Check the outcome of any interrupted command before running it again. If the attempt fails or automatic reconnection is off, use **Start over**.

### Import hosts from CSV

Open the menu next to **New host → Import**. Drop a CSV file under 16 MiB, review warnings, select rows and choose **Import**. The header `Hostname/IP` is required. Only SSH or blank protocol fields are accepted. An invalid port falls back to 22. Duplicate rows can create duplicate hosts.

```csv
Label,Hostname/IP,Protocol,Port,Username,Groups,Tags
API,api-east.example.com,ssh,22,demo,Lab/East,"api,staging"
Database,db.example.com,ssh,2222,demo,Lab/East,postgres
```

A slash separates group levels. Quote comma-separated tags. The optional `Password` column contains plaintext, so prefer adding credentials in the app.

## Terminal and files

When the tab bar fills up, click **…** to search open tabs. Hover over the cloud icon for sync status or click it to open **Settings → Synchronization**.

In the development build, Vim receives wheel events when mouse mode is on. After Vim exits, the wheel scrolls terminal history again. If the program has not enabled bracketed paste, Terust blocks the entire paste when it contains a line break, even a single trailing return. If you see **Paste blocked**, check the text and remove line breaks before retrying.

Press **⌘T** (**Ctrl+Shift+T** on Windows and Linux) or click **+** to search recent connections and open tabs. The list tracks up to 50 saved SSH hosts locally, even with logging off. **Settings → Theme** controls the app. **Settings → Terminal** controls the terminal font, color scheme, input options and emulated `TERM` for new sessions. An explicit host theme overrides the terminal default. Clearing it restores inheritance.

| Mac shortcut | Windows and Linux | Action |
| --- | --- | --- |
| ⌘L · ⌘⌥S | Ctrl+Shift+L · Ctrl+Alt+S | Open a local shell or select a serial device |
| ⌘K · ⌘J | Ctrl+Shift+K · Ctrl+Shift+J | Open the command palette or Jump To |
| ⌘F · ⌘. | Ctrl+Shift+F · Ctrl+. | Search terminal output or toggle the side panel |
| ⌘= · ⌘− · ⌘0 | Ctrl+= · Ctrl+− · Ctrl+0 | Increase, decrease or reset text size |
| ⌘P · ⌘⇧S | Ctrl+Shift+P · Ctrl+Shift+S | Open port forwarding or snippets |
| ⌘W · ⌘, | Ctrl+Shift+W · Ctrl+, | Close a tab or open Settings |

In **Settings → Shortcuts**, choose Mac, PC or disabled. Select an action and type the new shortcut. Esc cancels and Delete clears it. Autocomplete can suggest command names after two characters at a recognized prompt. **Import shell history** is off by default. When enabled, completion reads up to 256 KiB from the end of each local Bash and Zsh history file and keeps command names in memory.

**SFTP** opens two panes. Choose a source and destination, double-click a saved host in the picker and open the destination directory first. Select files on the source side and choose **Copy to target directory**. Confirm the direction and choose **Skip** or **Replace** if a name already exists. Check the transfer queue before closing. On macOS, remove file associations under **Settings → SFTP**. Windows and Linux use system defaults for supported local documents.

Use **Pause** and **Resume** in the transfer queue for single-file uploads and downloads. With **Settings → Terminal → Autoreconnect** enabled, the queue shows the delay before the next connection attempt. If login requires your input, resume manually. Verification reads back the uploaded portion from the server, which uses download bandwidth. If verification fails, check both files before choosing **Restart** to begin again.

Finish or cancel transfers before quitting. Closing the app loses resume points and may leave partial files on the server. Folder transfers, server-to-server copies and MCP transfers cannot resume.

Desktop SFTP uploads and remote copies apply permissions to each file, including files inside folders. New files inherit the source's ordinary Unix permission bits, subject to the destination server's creation policy (such as its umask). Windows local files have no Unix mode, so new uploads default to owner-only read/write or owner-only read for read-only files. The server sets permissions on new directories.

**Replace** keeps the destination file's ordinary permissions, owner and group. If the server cannot preserve them, the transfer stops before replacement. For files already changed to `0600` by an earlier version, use the remote pane's context menu to edit permissions. Special mode bits, ACLs and extended attributes are outside the scope of this transfer.

## Forward a port

Open **Vaults → Port Forwarding → New forwarding**. Choose a type, select the SSH host via **Hosts** and fill in the required fields. Close the completed form to save, then use the rule's **Connect** action. Use **Disconnect** to stop it. Saved rules do not start automatically on another device.

| Type | Where it listens | Example |
| --- | --- | --- |
| Local | Local computer | `127.0.0.1:15432` on your computer reaches `127.0.0.1:5432` as seen from the SSH host. |
| Remote | SSH host | Port 8080 on that host reaches a preview server on port 3000 on your computer. |
| Dynamic | Local computer | Configure an application to use the SOCKS listener at `127.0.0.1:1080`. No fixed destination is needed. |

![Port forwarding editor for the local database example](screenshots/forwarding.jpg)

Use a loopback bind address for access from the listening machine alone. Binding to all interfaces may expose the service to other machines. If a rule fails, check for an occupied port, an unavailable destination or a server policy that disallows forwarding.

## Reuse commands

![Snippets and packages with example diagnostic commands](screenshots/snippets.jpg)

- In **Vaults → Snippets**, enter a label and script. The library saves automatically. Press **E** to edit. Double-click or press Enter to run. With no saved targets, choose hosts in the picker. It remembers the selection by default. With targets already set, a run can open SSH sessions and send the script immediately.
- In a terminal's side panel, expand a snippet. **Paste** lets you inspect it first. **Run** sends it to the current session. Save sidebar edits explicitly.
- **Shell History** lists recent Bash and Zsh commands. Clicking one saves a snippet. Synced snippets may contain sensitive arguments even when password sync is off. Deleting a package also deletes its contents.

## Review agent tasks

[Connect a client and grant a test host](mcp.en.md#connect-codex) in **Settings → MCP**. With **Ask Before Execution**, ordinary commands open a floating approval panel over the current tab. Click the shield count in the tab bar to reopen a hidden request.

In the development build, **Agents → Overview** shows connected clients, active tasks and recent issues. Open **Activity** to find completed operations or **Host access** to review each client’s grants. See the [multi-host example](mcp.en.md#grouping-calls-in-agents).

## Logs and troubleshooting

**Settings → Logs → Personal** is off by default. Enabling it records new local, SSH and serial sessions. Output can include echoed secrets. Text, user and host details, bookmarks and comments are encrypted locally. Terminal output is a text history, so full-screen redraws can look different.

Open **Vaults → Logs**, choose a session and click **Saved** to bookmark it or **Add a comment** to annotate it. Press Enter or leave the field to save, Esc to cancel. Terust retains the most recent finished session per target plus bookmarks, with about 1 MiB of recent text per session. An ellipsis indicates trimming. Disabling logs keeps existing entries. **Delete existing logs** removes their content, bookmarks and comments after confirmation.

| Symptom | Check |
| --- | --- |
| Empty host list after restarting | Check the data directory and selected group. Temporary runs start in a new directory. |
| A saved key is missing on a second device | External key paths stay local. Rebind the file and check the vault's credential sync policy. |
| Sync is pending | Finish editing, then use [Sync now](sync.md#check-both-devices) on each device. |
| An agent connects but sees no hosts | [Verify the host and save a grant](mcp.en.md#grant-access) for that client. |

[Back to Terust](../README.md) · [Security](../SECURITY.md)
