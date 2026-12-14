// Issue a short-lived setup invitation for an empty, operator-owned D1.
import { execFileSync } from "node:child_process";
import { randomBytes, createHash } from "node:crypto";
import { mkdirSync, writeFileSync, existsSync, renameSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { invitationDirectory } from "./setup-path.mjs";

process.chdir(import.meta.dirname);
const url = new URL(process.argv[2]);
if (url.protocol !== "https:" || url.href !== url.origin + "/")
  throw new Error("Pass only the deployed HTTPS origin.");
const config = existsSync("wrangler.local.jsonc") ? "wrangler.local.jsonc" : "wrangler.jsonc";
const dir = invitationDirectory(process.platform, homedir(), process.env);
mkdirSync(dir, { recursive: true, mode: 0o700 });
const token = randomBytes(32).toString("base64url");
const digest = createHash("sha256").update(token).digest("base64url");
const query = `INSERT OR REPLACE INTO setup(id,digest,expires)
SELECT 1,'${digest}',unixepoch()+172800 WHERE NOT EXISTS(SELECT 1 FROM vault)
RETURNING expires`;
const result = JSON.parse(
  execFileSync(
    process.execPath,
    [
      "node_modules/wrangler/bin/wrangler.js",
      "d1",
      "execute",
      "DB",
      "-c",
      config,
      "--remote",
      "--json",
      "--command",
      query,
    ],
    { encoding: "utf8" },
  ),
);
const expires = result[0].results[0]?.expires;
if (!expires)
  throw new Error("This instance is already paired. Use device approval or your recovery code.");
const invitation = join(dir, "Setup.txt");
// Replace the credential atomically without following existing symlinks.
const temp = join(dir, randomBytes(16).toString("hex"));
writeFileSync(temp, url.origin + "#" + token, { mode: 0o600, flag: "wx" });
renameSync(temp, invitation);
console.log(
  "Single-use invitation saved:",
  invitation,
  "Expires",
  new Date(expires * 1000).toISOString(),
);
