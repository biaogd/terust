import assert from "node:assert/strict";
import { generateKeyPairSync, verify as verifySignature } from "node:crypto";
import { signUpdate } from "./sign-update.mjs";
import { execFileSync, spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { checkPrivatePaths, checkVersion, checksums, verify } from "./release.mjs";
import { assemble, files } from "./release-assets.mjs";
import { copyPluginInputs, pluginInputs, screenshots, sourceFile, sourcePaths } from "./release-sources.mjs";
import { changes, matrix } from "./ci-matrix.mjs";
import { invitationDirectory } from "../sync-server/cloudflare/setup-path.mjs";

test("CI narrows known edits and runs every platform for uncertain changes and releases", () => {
  const names = diff => matrix(diff).map(({ os, task }) => os + "/" + task);
  const edits = (...files) => files.map(file => "M\0" + file + "\0").join("");
  const all = names("");
  assert.equal(new Set(all).size, 7);
  assert.deepEqual(all.filter(name => name.startsWith("macos-")),
    ["macos-26/clippy", "macos-26/test", "macos-26/bundle"]);
  assert.deepEqual(names(edits("README.md", "docs/guide.zh-CN.md")), []);
  assert.deepEqual(names(edits("scripts/test-linux.sh")), ["ubuntu-24.04/test"]);
  assert.deepEqual(names(edits("scripts/test-windows.ps1")), ["windows-2025/test"]);
  assert.deepEqual(names(edits("scripts/build-app.sh")), ["macos-26/bundle"]);
  assert.deepEqual(names(edits("README.md", "sync-server/cloudflare/worker.mjs")),
    ["macos-26/test", "ubuntu-24.04/test", "windows-2025/test"]);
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

test("both languages reference the same reviewed product screenshots", () => {
  const used = new Set();
  for (const [en, zh] of [["README.md", "README.zh-CN.md"], ["docs/guide.md", "docs/guide.zh-CN.md"],
    ["docs/mcp.en.md", "docs/mcp.md"]]) {
    const images = file => [...readFileSync(file, "utf8").matchAll(/!\[[^\]]*\]\(((?:docs\/)?screenshots\/[^)]+)\)/g)]
      .map(([, path]) => file.startsWith("docs/") ? "docs/" + path : path);
    const paths = images(en);
    assert.deepEqual(images(zh), paths, zh);
    for (const path of paths) {
      assert.ok(sourceFile(path), path);
      assert.equal(readFileSync(path).readUInt16BE(), 0xffd8, path);
      used.add(path);
    }
  }
  assert.deepEqual(used, new Set(screenshots));
});

test("source archive has no implicit inclusion of private or generated files", () => {
  for (const file of ["Cargo.lock", "apps/desktop/src/main.rs", "crates/vault/migrations/026_recent_connections.sql",
    "docs/screenshots/terminal.jpg", "sync-server/cloudflare/wrangler.jsonc", "releases/v0.1.0.md",
    ".github/workflows/release.yml", "scripts/release.test.mjs", "scripts/test-linux.sh",
    "scripts/ci-matrix.mjs", "scripts/test-workspace.sh", "scripts/test-windows.ps1",
    "scripts/release-assets.mjs", "scripts/archive-linux.sh", "scripts/package-linux.sh", "scripts/package-windows.ps1",
    "scripts/terust.iss", "scripts/about.toml", "scripts/build-release-plugins.sh",
    "packages/cli/bundle.ts", "packages/ui/layout.tsx", "runtimes/quickjs/build.sh",
    "packages/package-lock.json", "packages/cli/terust.mjs", "packages/cli/template/main.tsx",
    "packages/solid/package.json", "packages/solid/build.mjs", "packages/solid/tsconfig.build.json",
    "packages/solid/universal.ts", "packages/solid/components.ts", "packages/solid/patch.ts",
    "packages/cli/solid.mjs", "packages/tests/solid.tsx",
    "packages/tests/npm-smoke.mjs",
    "plugins/docker/src/main.tsx", "plugins/monitor/plugin.toml", "plugins/monitor/bench/tests/solid.rs",
    "plugins/monitor/bench/src/docker.rs", "plugins/monitor/bench/epoch.jsonl",
    "plugins/monitor/bench/refresh.jsonl", "docs/plugin-runtime-benchmark.md",
    "crates/xattr-compat/Cargo.toml", "crates/xattr-compat/src/lib.rs"]) {
    assert.ok(sourceFile(file), file);
  }
  for (const file of [".git/config", ".env", "Setup.txt", "id_ed25519", "certificate.p12", "keys/AuthKey.p8",
    "docs/screenshots/private.jpg", "docs/parity/session.png", "docs/acceptance/mcp.md", "docs/private/data.md",
    "docs/prototypes/docker.html", "docs/prototypes/monitor.html", "plugins/monitor/bench/private.jsonl",
    "sync-server/cloudflare/wrangler.local.jsonc", "sync-server/cloudflare/.dev.vars", "target/release/terust",
    "plugins/docker/src/lib.rs", "plugins/monitor/src/lib.rs", "target/quickjs/bundled-plugins.json",
    "packages/solid/dist/index.js", "packages/solid/dist/index.d.ts", "packages/cli/.npmrc", "packages/node_modules/esbuild/package.json",
    "scripts/setup.exe", "scripts/other.iss", "dist/prepared/SHA256SUMS", "scripts/secrets.ps1",
    "apps/desktop/src/../secrets.rs", "apps/desktop/src/.hidden.rs", "apps/desktop/src//invalid.rs"]) {
    assert.equal(sourceFile(file), false, file);
  }
});

test("portable plugin inputs are verified and only staged for native builds", t => {
  const dir = mkdtempSync(join(tmpdir(), "terust-bundle-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const prepared = join(dir, "prepared");
  mkdirSync(prepared);
  const expected = files("1.2.3", "prepared");
  for (const name of expected) writeFileSync(join(prepared, name), name);
  checksums(prepared);
  verify(prepared, expected);
  const stage = join(dir, "native");
  copyPluginInputs(prepared, stage);
  for (const name of pluginInputs) {
    assert.equal(readFileSync(join(stage, name), "utf8"), name);
    for (const kind of ["macos", "linux", "win32"]) assert.ok(!files("1.2.3", kind).includes(name));
  }
  writeFileSync(join(prepared, "bundled-plugins.json"), "changed");
  assert.throws(() => verify(prepared, expected));
});

test("embedded home or checkout paths stop packaging", () => {
  checkPrivatePaths(Buffer.from("/terust/crates/vault"), ["/example/home"]);
  assert.throws(() => checkPrivatePaths(Buffer.from("x\0/example/home/build"), ["/example/home"]));
  for (const enc of ["utf8", "utf16le"]) {
    for (const path of ["C:\\Users\\tester\\cargo", "C:/Users/tester/cargo"]) {
      assert.throws(() => checkPrivatePaths(Buffer.from(path, enc), ["C:\\Users\\tester"]));
    }
  }
});

function fixtures(t, version, mode) {
  const root = mkdtempSync(join(tmpdir(), "terust-release-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  for (const platform of ["macos", "win32", "linux"]) {
    const dir = join(root, platform);
    mkdirSync(dir);
    for (const asset of files(version, platform, mode)) writeFileSync(join(dir, asset), platform);
    checksums(dir);
  }
  return root;
}

test("update signatures bind version, release notes and all native installer hashes", t => {
  const { privateKey, publicKey } = generateKeyPairSync("ed25519");
  const pem = privateKey.export({ type: "pkcs8", format: "pem" });
  const expected = publicKey.export({ type: "spki", format: "der" }).subarray(-32).toString("hex");
  const root = fixtures(t, "1.2.3", "preview");
  assemble(root, "1.2.3", "preview");
  const dir = join(root, "combined");
  const sign = key => signUpdate(dir, "v1.2.3", "preview", pem, key);
  assert.throws(() => sign("invalid"), /does not match/);
  sign(expected);
  const bytes = readFileSync(join(dir, "update.json"));
  const sig = readFileSync(join(dir, "update.sig"));
  assert.ok(verifySignature(null, bytes, publicKey, sig));
  const data = JSON.parse(bytes);
  assert.equal(data.version, "1.2.3");
  assert.match(data.notes, /installers are unsigned/);
  assert.deepEqual(data.packages.map(file => file.name).sort(), [
    "Terust-1.2.3-Linux-amd64.deb", "Terust-1.2.3-Linux-amd64.tar.gz",
    "Terust-1.2.3-Windows-x64-Setup.exe", "Terust-1.2.3-macOS-arm64-adhoc.dmg",
  ]);
  for (const file of data.packages) {
    assert.equal(file.size, readFileSync(join(dir, file.name)).length);
    assert.match(file.sha256, /^[0-9a-f]{64}$/);
  }
  bytes[0] ^= 1;
  assert.ok(!verifySignature(null, bytes, publicKey, sig));
});

test("desktop preview and notarized builds verify every installer and source", t => {
  for (const [version, mode] of [["1.2.3-rc.4", "preview"], ["1.2.3", "notarized"]]) {
    const root = fixtures(t, version, mode);
    assemble(root, version, mode);
    const combined = join(root, "combined");
    const prefix = "Terust-" + version;
    verify(combined, [prefix + "-Windows-x64-Setup.exe", prefix + "-Linux-amd64.deb",
      prefix + "-Linux-amd64.tar.gz",
      prefix + "-macOS-arm64" + (mode === "preview" ? "-adhoc" : "") + ".dmg",
      prefix + "-crates.tar.gz", prefix + "-source.tar.gz", "RELEASE-NOTES.md", "THIRD-PARTY-NOTICES.txt"]);
    const notes = readFileSync(join(combined, "RELEASE-NOTES.md"), "utf8");
    assert.match(notes, /installers are unsigned/);
    assert.ok(notes.includes(prefix + "-Linux-amd64.tar.gz"));
    assert.ok(notes.includes("./bin/terust"));
    assert.throws(() => assemble(root, version, mode));
  }
});

test("assembly fails closed on missing, extra, tampered, linked and mismatched files", t => {
  const root = fixtures(t, "1.2.3", "preview");
  const dir = join(root, "linux");
  const deb = join(dir, "Terust-1.2.3-Linux-amd64.deb");
  const assemblePreview = () => assemble(root, "1.2.3", "preview");
  assert.throws(() => assemble(root, "1.2.3", "notarized"), /contents/);
  assert.throws(() => assemble(root, "1.2.4", "preview"), /contents/);
  assert.throws(() => files("../1", "linux"));
  assert.throws(() => files("1.2.3", "win32", "unsigned"));
  writeFileSync(join(dir, "secret"), "extra");
  assert.throws(assemblePreview, /contents/);
  rmSync(join(dir, "secret"));
  const archive = join(dir, "Terust-1.2.3-Linux-amd64.tar.gz");
  rmSync(archive);
  assert.throws(assemblePreview, /contents/);
  writeFileSync(archive, "modified");
  assert.throws(assemblePreview, /checksum/);
  writeFileSync(archive, "linux");
  writeFileSync(deb, "modified");
  assert.throws(assemblePreview, /checksum/);
  rmSync(deb);
  assert.throws(assemblePreview, /contents/);
  symlinkSync(join(dir, "SHA256SUMS"), deb);
  assert.throws(assemblePreview, /regular/);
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
