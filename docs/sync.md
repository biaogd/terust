[Terust](../README.md) · English · [简体中文](sync-design.md)

# Sync your devices

Terust works locally until you enable sync. Each personal vault uses **one Cloudflare Worker and one D1 database**, shared by your own devices. The project does not operate a public service. If you already have a management device, skip deployment and [pair another device](#pair-another-device).

## Deploy once

You need Node.js 24, npm, a Cloudflare account with Workers and D1 access, and a copy of the source tree. The example uses `terust-sync` as the resource name. If it is taken in your account, pick a unique name and use it consistently in the commands and local configuration. Review the [D1 limits](https://developers.cloudflare.com/d1/platform/limits/) for your plan.

From the repository root, install the locked CLI and create an empty database.

```sh
cd sync-server/cloudflare
npm ci --ignore-scripts
./node_modules/.bin/wrangler login
./node_modules/.bin/wrangler d1 create terust-sync --no-update-config
cp -n wrangler.jsonc wrangler.local.jsonc
```

In `wrangler.local.jsonc`, add `database_id` to the first entry in `d1_databases`. Use the UUID Wrangler returned. Keep the `DB` binding and migrations directory. If you chose another resource name, update both the top-level `name` and the database's `database_name`. Leave the tracked template unchanged.

```json
{
  "binding": "DB",
  "database_name": "terust-sync",
  "database_id": "REPLACE_WITH_DATABASE_UUID",
  "migrations_dir": "migrations"
}
```

The example above is one array entry. Apply the migration, then deploy the Worker.

```sh
./node_modules/.bin/wrangler d1 migrations apply DB --remote -c wrangler.local.jsonc
./node_modules/.bin/wrangler deploy -c wrangler.local.jsonc
```

Replace the sample origin with the HTTPS origin from the deployment. Use only the scheme and hostname. Check that the response identifies `terust-sync` version `1`.

```sh
origin='https://terust-sync.example.workers.dev'
curl -fsS "$origin/health"
```

If the check succeeds, generate a one-time invitation in the same shell.

```sh
node setup.mjs "$origin"
```

Only the invitation digest and expiry are written to D1. The script saves the full invitation on the deployment machine. It expires after 48 hours or first use. Running setup again on an empty instance replaces the previous invitation. It cannot reset an existing vault. Keep the file out of chat, issues and commits.

| Deployment machine | Invitation file |
| --- | --- |
| macOS | `~/Library/Application Support/Terust Sync/Setup.txt` |
| Linux | `$XDG_DATA_HOME/terust/sync/Setup.txt` or `~/.local/share/terust/sync/Setup.txt` |
| Windows | `%LOCALAPPDATA%\Terust\sync\Setup.txt` |

The file uses mode 0600 on Unix and inherits the user directory's permissions on Windows. Setting `TERUST_DATA_DIR` disables automatic invitation discovery in Desktop.

## Create the vault

1. Back up your local data. In **Settings → Synchronization**, choose **Use local invitation** on the device where you deployed the Worker, or paste the full invitation on your first device.
2. Decide whether to enable **Sync keys and identities** before creating the vault. It defaults to off. You cannot change this policy in place later.
3. Click **Create Vault** and verify the origin, record count and credential policy. Choose **Copy recovery code**. Save the full code securely outside Terust, then clear the clipboard. Anyone with the code can take control of the vault.
4. Select **I saved it · Create Vault** to upload the first encrypted snapshot. This device manages pairing and revocation.

## Pair another device

| Device | Action |
| --- | --- |
| New device | Open **Settings → Synchronization → Create device request → Copy device request**. Keep Terust running. A fresh local vault is easiest to merge. |
| Management device | Paste the request, choose **Approve device request** and compare device IDs on both screens. Confirm only a match. Send **Copy approval** back over a trusted channel. |
| New device | Paste the approval, choose **Join with approval**, review the counts and policy, then **Confirm and merge**. Back up any existing local records first. |

If you quit Terust on the new device before confirmation, revoke the incomplete pairing on the management device and start again. Only use an invitation to initialize an empty server. Existing vaults accept device approvals.

## Check both devices

A green cloud with a check mark means the last sync succeeded. Blue arrows indicate a sync in progress. A red cloud with an exclamation mark indicates a failure or conflict. Hover over the icon for the status and, when synced, the last successful check time. Click it to open synchronization settings.

While Terust runs, it attempts sync every 60 seconds. Finish open edits first. Choose **Sync now** on the device where you made a change, then on the other one. Check that both show **Pending 0**, **Synced with server** and the same revision. A device appearing in the list means it was authorized. It may still be behind.

| Status | What to do |
| --- | --- |
| Pending or Finish editing | Close the editor after saving. Pending includes deletions. |
| Sync paused | Choose **Resume** for automatic checks. Manual sync still works. |
| Sync failed | Check the server's health, device clocks and the last success time. A failed upload can follow a successful download. |
| Sync conflict | Compare local and remote changes. The choice applies to the current set of conflicts. Back up both sides before deciding. |

Unrelated changes can merge automatically. Same-name hosts created independently keep separate IDs. Concurrent updates to a target and its references can require a decision. A stale revision requires another sync attempt. Before joining a non-empty vault, resolve overlapping changes or start with an empty local vault.

## What travels

| Records | Behavior |
| --- | --- |
| Hosts, groups and tags | SSH and Telnet settings, group hierarchy, port inheritance and theme overrides sync. |
| Passwords and keys | With the explicit credential option, saved SSH and Telnet passwords, managed keys and certificates sync. External key files and paths, hardware keys, agent sockets and one-time codes stay local. Rebind missing files on each device. |
| Host fingerprints | Synced fingerprints are candidates. Check them locally before connecting or granting MCP access. A changed or removed fingerprint can invalidate existing trust. |
| Snippets and forwarding rules | Packages, scripts, saved targets and rules sync. A script may contain secrets even with credential sync off. Sync does not execute scripts or start listeners. |
| Local only | Running sessions, recent connections, logs, MCP clients and permissions, layout, global preferences, terminal history, transfers and clipboard contents. |

## Recovery and limits

- **Disconnect** unlinks this device but leaves local data. **Revoke** on the management device blocks future access and rotates the sync data key. It cannot erase downloaded copies. Rotate affected SSH credentials if a device is lost.
- If the management device is lost, paste the recovery code into an unpaired client and select **Recover**. Confirm the operation to rotate the key and become the new manager. Re-pair all previous devices. If confirmation was interrupted, use **Retry recovery**.
- The recovery code needs the existing encrypted data. Back up D1 and your local data separately. Retain access to the [credential store for your platform](guide.md#installation-and-upgrades). The server offers no version browser or automatic off-site backup. Losing all authorized devices and the recovery code can make the data unreadable.
- Devices sign requests and encrypt records locally. [HPKE](https://www.rfc-editor.org/rfc/rfc9180.html) wraps a random data key for each recipient. The service sees metadata including device public keys, IP addresses, timing, sizes and revisions. The protocol has not been independently audited.
- Each encoded snapshot is limited to 1,500,000 bytes. A vault supports up to 32 devices. Reads allow 90 seconds of clock skew. Upgrade all paired clients before using newer record types.

[Desktop guide](guide.md) · [MCP setup](mcp.en.md)
