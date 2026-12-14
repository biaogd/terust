// An isolated, disposable workerd and D1. No Cloudflare login or remote switches.
import { execFileSync, spawn } from "node:child_process";
import { randomBytes, createHash } from "node:crypto";
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { setTimeout as wait } from "node:timers/promises";

process.chdir(import.meta.dirname);
const dir = mkdtempSync(join(tmpdir(), "terust-sync-"));
const port = 15000 + Math.floor(Math.random() * 30000);
const origin = "http://127.0.0.1:" + port;
const token = randomBytes(32).toString("base64url");
const digest = createHash("sha256").update(token).digest("base64url");
const cli = ["node_modules/wrangler/bin/wrangler.js"];
const local = ["--local", "--persist-to", dir];
process.env.WRANGLER_SEND_METRICS = "false";
process.env.WRANGLER_HIDE_BANNER = "true";
const d1 = (...args) =>
  execFileSync(process.execPath, [...cli, "d1", ...args, ...local], { encoding: "utf8" });
d1("migrations", "apply", "DB");
d1("execute", "DB", "--command", `INSERT INTO setup VALUES(1,'${digest}',unixepoch()+900)`);
const worker = spawn(
  process.execPath,
  [
    ...cli,
    "dev",
    ...local,
    "--ip",
    "127.0.0.1",
    "--port",
    String(port),
    "--show-interactive-dev-session=false",
  ],
  { stdio: "inherit", detached: true },
);
try {
  for (let i = 0; i < 120; i++) {
    if ((await fetch(origin + "/health").catch(() => null))?.ok) break;
    if (worker.exitCode !== null || i === 119) throw new Error("Local worker failed");
    await wait(250);
  }
  execFileSync(
    "cargo",
    [
      "test",
      "--locked",
      "-p",
      "terust-sync",
      "--test",
      "cloudflare",
      "--",
      "--ignored",
      "--nocapture",
    ],
    {
      env: { ...process.env, TERUST_TEST_INVITATION: origin + "#" + token },
      stdio: "inherit",
    },
  );
  if ((await fetch(origin + "/v1/vault")).status !== 403)
    throw new Error("Unauthenticated read accepted");
  const guest = await fetch(origin + "/v1/vault", {
    method: "PUT",
    headers: { "Content-Type": "application/json" },
    body: "{}",
  });
  if (guest.ok) throw new Error("Unsigned update accepted");
  const result = d1(
    "execute",
    "DB",
    "--command",
    "SELECT header,vault_data FROM vault UNION ALL SELECT '',data FROM delta",
    "--json",
  );
  // A random base64url ciphertext can contain "QA-" or "lab". Check complete
  // fixture values and inspect the bytes too, so encoding alone cannot pass.
  const marker = /QA-(?:private-key|password|telnet|device|snippet|test|package|local|right)|localhost|"lab"|echo /;
  const rows = JSON.parse(result)[0].results;
  if (!rows.length) throw new Error("No stored vault to inspect");
  for (const { header, vault_data: blob } of rows) {
    if (marker.test(header) || marker.test(blob) || marker.test(Buffer.from(blob, "base64url").toString())) {
      throw new Error("Found fixture plaintext");
    }
  }
  if (
    JSON.parse(d1("execute", "DB", "--command", "SELECT * FROM setup", "--json"))[0].results.length
  )
    throw new Error("Invitation still present");
} finally {
  if (worker.exitCode === null) {
    if (process.platform === "win32") {
      execFileSync("taskkill.exe", ["/pid", String(worker.pid), "/t", "/f"], { stdio: "ignore" });
    } else {
      process.kill(-worker.pid, "SIGTERM");
    }
  }
}
