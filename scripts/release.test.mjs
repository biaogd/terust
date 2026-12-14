import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { checkPrivatePaths, checkVersion, checksums } from "./release.mjs";
import { sourceFile, sourcePaths } from "./release-sources.mjs";
import { changes, matrix } from "./ci-matrix.mjs";
import { invitationDirectory } from "../sync-server/cloudflare/setup-path.mjs";

test("CI narrows known edits and runs every platform for uncertain changes and releases", () => {
  const names = diff => matrix(diff).map(({ os, task }) => os + "/" + task);
  const edits = (...files) => files.map(file => "M\0" + file + "\0").join("");
  const all = names("");
  assert.equal(new Set(all).size, 7);
  assert.deepEqual(names(edits("README.md", "docs/guide.zh-CN.md")), []);
  assert.deepEqual(names(edits("scripts/test-linux.sh")), ["ubuntu-24.04/test"]);
  assert.deepEqual(names(edits("scripts/test-windows.ps1")), ["windows-2025/test"]);
  assert.deepEqual(names(edits("scripts/build-app.sh")), ["macos-15/bundle"]);
  assert.deepEqual(names(edits("README.md", "sync-server/cloudflare/worker.mjs")),
    ["macos-15/test", "ubuntu-24.04/test", "windows-2025/test"]);
  for (const diff of [edits("README.md", "Cargo.lock"), edits(".github/workflows/ci.yml"),
    edits("apps/desktop/src/main.rs"), "D\0README.md\0", "M\0docs/guide.md\0M\0", "M\0README.md"]) {
    assert.deepEqual(names(diff), all);
  }
  for (const event of ["workflow_dispatch", "push"]) {
    assert.equal(changes({ GITHUB_EVENT_NAME: event, GITHUB_REF: "refs/tags/v1", PUSH_BASE: "a".repeat(40) }), "");
  }
});

test("the invitation follows native data directories, never a test vault", () => {
  const env = { TERUST_DATA_DIR: "/mock" };
  assert.ok(sourceFile("sync-server/cloudflare/setup-path.mjs"));
  assert.equal(invitationDirectory("darwin", "/home/t", env), "/home/t/Library/Application Support/Terust Sync");
  assert.equal(invitationDirectory("linux", "/home/t", env), "/home/t/.local/share/terust/sync");
  assert.equal(invitationDirectory("linux", "/home/t", { XDG_DATA_HOME: "relative" }), "/home/t/.local/share/terust/sync");
  assert.equal(invitationDirectory("linux", "/home/t", { XDG_DATA_HOME: "/data" }), "/data/terust/sync");
  assert.equal(invitationDirectory("win32", "", { LOCALAPPDATA: "D:\\用户目录" }), "D:\\用户目录\\Terust\\sync");
  assert.throws(() => invitationDirectory("win32", "", env));
  assert.throws(() => invitationDirectory("win32", "", { LOCALAPPDATA: "\\relative" }));
});

test("Cargo version, tag and build number must agree", () => {
  for (const v of ["0.1.0", "12.3.4", "1.0.0-rc.2", "0.2.0-beta.1", "1.2.3-alpha.4"]) {
    checkVersion(v, "v" + v, "9999");
  }
  for (const bad of ["latest", "0.1", "1.0.0+local", "01.1.0", "0.1.0/other", "1.0.0-rc.0"]) {
    assert.throws(() => checkVersion(bad, "v" + bad, "1"));
  }
  for (const tag of ["v0.1.1", "0.1.0", "v0.1.0-beta.3", "v0.1.0/../../x"]) {
    assert.throws(() => checkVersion("0.1.0", tag, "1"));
  }
  for (const bad of ["", "0", "01", "1.0", "10000", " 10"]) {
    assert.throws(() => checkVersion("0.1.0", "v0.1.0", bad));
  }
});

test("previews follow unstaged moves without masking missing files in tag builds", t => {
  const dir = mkdtempSync(join(tmpdir(), "terust-move-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  execFileSync("git", ["init", "-q", dir]);
  writeFileSync(join(dir, "before.txt"), "fixture");
  execFileSync("git", ["-C", dir, "add", "-f", "before.txt"]);
  renameSync(join(dir, "before.txt"), join(dir, "after.txt"));
  assert.deepEqual(sourcePaths(false, dir), ["after.txt"]);
  assert.ok(sourcePaths(true, dir).includes("before.txt"));
});

test("source archive has no implicit inclusion of private or generated files", () => {
  for (const file of ["Cargo.lock", "apps/desktop/src/main.rs", "crates/vault/migrations/026_recent_connections.sql",
    "docs/screenshots/terminal.jpg", "sync-server/cloudflare/wrangler.jsonc", "releases/v0.1.0.md",
    ".github/workflows/release.yml", "scripts/release.test.mjs", "scripts/test-linux.sh",
    "scripts/ci-matrix.mjs", "scripts/test-workspace.sh", "scripts/test-windows.ps1",
    "crates/xattr-compat/Cargo.toml", "crates/xattr-compat/src/lib.rs"]) {
    assert.ok(sourceFile(file), file);
  }
  for (const file of [".git/config", ".env", "Setup.txt", "id_ed25519", "certificate.p12", "keys/AuthKey.p8",
    "docs/screenshots/private.jpg", "docs/parity/session.png", "docs/acceptance/mcp.md", "docs/private/data.md",
    "sync-server/cloudflare/wrangler.local.jsonc", "sync-server/cloudflare/.dev.vars", "target/release/terust",
    "apps/desktop/src/../secrets.rs", "apps/desktop/src/.hidden.rs", "apps/desktop/src//invalid.rs"]) {
    assert.equal(sourceFile(file), false, file);
  }
});

test("embedded home or checkout paths stop packaging", () => {
  checkPrivatePaths(Buffer.from("/terust/crates/vault"), ["/example/home"]);
  assert.throws(() => checkPrivatePaths(Buffer.from("x\0/example/home/build"), ["/example/home"]));
});

test("checksums cover assets, detect tampering and cannot be silently replaced", t => {
  const dir = mkdtempSync(join(tmpdir(), "terust-release-test-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "b.dmg"), "payload");
  writeFileSync(join(dir, "a.txt"), "hello");
  checksums(dir);
  assert.deepEqual(readFileSync(join(dir, "SHA256SUMS"), "utf8").trim().split("\n")
    .map(row => row.slice(66)), ["a.txt", "b.dmg"]);
  assert.throws(() => checksums(dir));
  writeFileSync(join(dir, "b.dmg"), "changed");
  const verify = spawnSync("shasum", ["-a", "256", "-c", "SHA256SUMS"], { cwd: dir });
  assert.equal(verify.status, 1);
});

test("signing helper refuses to touch a local keychain outside the tag job", () => {
  const r = spawnSync("bash", ["scripts/sign-macos.sh"], { env: { PATH: process.env.PATH } });
  assert.equal(r.status, 1);
});
