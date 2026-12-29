import { execFileSync, spawnSync } from "node:child_process";
import {
  copyFileSync, existsSync, lstatSync, mkdirSync, mkdtempSync, readFileSync, readdirSync,
  readlinkSync, renameSync, rmSync, rmdirSync, symlinkSync, writeFileSync,
} from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { parseArgs } from "node:util";
import { copyPluginInputs, dependencySources, digest, pluginInputs, projectSources, screenshots } from "./release-sources.mjs";

const run = (cmd, ...args) => execFileSync(cmd, args, { stdio: "inherit" });
const read = (cmd, ...args) => execFileSync(cmd, args, { encoding: "utf8" }).trim();
const text = path => readFileSync(path, "utf8");
const requireThat = (ok, message) => { if (!ok) throw new Error(message); };

export function checkVersion(version, tag, build) {
  const valid = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-(?:alpha|beta|rc)\.[1-9]\d*)?$/;
  requireThat(valid.test(version) && tag === "v" + version, "Expected tag v" + version);
  requireThat(/^[1-9]\d{0,3}$/.test(build), "Build number must be 1–9999");
}

function checkTag(tag) {
  const head = read("git", "rev-parse", "HEAD");
  requireThat(read("git", "rev-parse", "--verify", "refs/tags/" + tag + "^{commit}") === head,
    "Release tag must point to HEAD");
  requireThat(!read("git", "status", "--porcelain", "--untracked-files=all"), "Dirty release checkout");
  if (process.env.GITHUB_REF) requireThat(process.env.GITHUB_REF === "refs/tags/" + tag, "Unexpected release ref");
  if (process.env.GITHUB_SHA) requireThat(process.env.GITHUB_SHA === head, "Unexpected release commit");
}

export function checkPrivatePaths(bytes, roots) {
  for (const root of roots) {
    if (!root || root === "/") continue;
    for (const prefix of new Set([root + "/", root + "\\", root.replaceAll("\\", "/") + "/"])) {
      for (const encoding of ["utf8", "utf16le"]) {
        const offset = bytes.indexOf(Buffer.from(prefix, encoding));
        if (offset < 0) continue;
        const relative = bytes.subarray(offset, offset + 400).toString(encoding).slice(prefix.length);
        const crate = relative.match(/registry[\\/]src[\\/][^\\/]+[\\/]([\w.-]+)/)?.[1];
        const owner = crate || (root === homedir() ? "home" : "checkout");
        throw new Error(`Local build path found in release output (${owner}, ${encoding}, byte ${offset})`);
      }
    }
  }
}

function sign(path, app, identity) {
  const args = ["--force", "--sign", identity || "-"];
  if (identity) {
    args.push("--timestamp");
    if (app) args.push("--options", "runtime");
    if (process.env.TERUST_KEYCHAIN) args.push("--keychain", process.env.TERUST_KEYCHAIN);
  }
  run("codesign", ...args, path);
  run("codesign", "--verify", "--strict", path);
  if (identity) {
    // The designated requirement checks the leaf certificate, not the display name supplied by CI.
    run("codesign", "--verify", "-R=anchor apple generic and certificate leaf[field.1.2.840.113635.100.6.1.13] exists", path);
  }
}

function notarize(archive, stapleTo) {
  const args = ["notarytool", "submit", archive, "--wait", "--timeout", "25m",
    "--output-format", "json", "--keychain-profile", process.env.TERUST_NOTARY_PROFILE];
  if (process.env.TERUST_KEYCHAIN) args.push("--keychain", process.env.TERUST_KEYCHAIN);
  const result = JSON.parse(read("xcrun", ...args));
  requireThat(result.status === "Accepted", "Apple notarization failed: " + result.id);
  run("xcrun", "stapler", "staple", stapleTo);
  run("xcrun", "stapler", "validate", stapleTo);
}

export function verifyImage(dmg, version, build, notarized) {
  run("hdiutil", "verify", "-quiet", dmg);
  const mount = mkdtempSync(join(tmpdir(), "terust-verify-"));
  let mounted = false;
  try {
    run("hdiutil", "attach", "-quiet", "-readonly", "-nobrowse", "-noautoopen", "-mountpoint", mount, dmg);
    mounted = true;
    const app = join(mount, "Terust.app");
    const plist = join(app, "Contents/Info.plist");
    const key = name => read("plutil", "-extract", name, "raw", "-o", "-", plist);
    requireThat(readlinkSync(join(mount, "Applications")) === "/Applications", "Bad Applications link");
    requireThat(readdirSync(mount).filter(p => !p.startsWith(".")).sort().join() === "Applications,Terust.app",
      "Unexpected DMG contents");
    requireThat(key("CFBundleIdentifier") === "dev.terust.desktop" &&
      key("CFBundleShortVersionString") === version.split("-")[0] &&
      key("TerustVersion") === version && key("CFBundleVersion") === build, "Bundle metadata mismatch");
    const exe = join(app, "Contents/MacOS/Terust");
    requireThat(read("lipo", "-archs", exe) === "arm64", "Expected arm64 executable");
    checkPrivatePaths(readFileSync(exe), [process.cwd(), homedir(), "/Users", "/Volumes"]);
    run("codesign", "--verify", "--strict", app);
    // Only run the just-built CLI. A fresh directory must never open Desktop or the user's vault.
    const empty = mkdtempSync(join(tmpdir(), "terust-smoke-"));
    try {
      const smoke = spawnSync(exe, ["hosts", "list"], {
        env: { PATH: "/usr/bin:/bin", HOME: empty, TERUST_DATA_DIR: empty },
        timeout: 15000, encoding: "utf8",
      });
      requireThat(smoke.status === 1 && smoke.stderr.includes("Configure MCP in Terust Settings first."),
        "Isolated CLI launch failed");
    } finally {
      rmSync(empty, { recursive: true, force: true });
    }
    for (const file of ["LICENSE", "README.md", "README.zh-CN.md", "THIRD_PARTY.md", "SECURITY.md",
      "CHANGELOG.md", "docs/guide.md", "docs/guide.zh-CN.md", ...screenshots]) {
      run("cmp", file, join(app, "Contents/Resources", file));
    }
    run("cmp", join(dirname(dmg), "THIRD-PARTY-NOTICES.txt"), join(app, "Contents/Resources/THIRD-PARTY-NOTICES.txt"));
    if (notarized) {
      run("codesign", "--verify", "--strict", dmg);
      for (const item of [app, dmg]) run("xcrun", "stapler", "validate", item);
      run("spctl", "--assess", "--type", "execute", app);
      run("spctl", "--assess", "--type", "open", "--context", "context:primary-signature", dmg);
    }
  } finally {
    if (mounted) run("hdiutil", "detach", "-quiet", mount);
    if (existsSync(mount)) rmdirSync(mount);
  }
}

export function verify(folder, expected) {
  const names = readdirSync(folder).sort();
  requireThat(names.join("\n") === [...expected, "SHA256SUMS"].sort().join("\n"), "Unexpected release contents");
  for (const name of names) requireThat(lstatSync(join(folder, name)).isFile(), "Expected regular files");
  const manifest = [...expected].sort().map(name =>
    digest(readFileSync(join(folder, name))) + "  " + name + "\n").join("");
  requireThat(readFileSync(join(folder, "SHA256SUMS"), "utf8").replaceAll("\r\n", "\n") === manifest,
    "Wrong file name or checksum in " + folder);
}

export function checksums(dir) {
  const rows = readdirSync(dir).sort().map(name => {
    requireThat(/^[a-zA-Z0-9._-]+$/.test(name) && name !== "SHA256SUMS", "Invalid asset name");
    return digest(readFileSync(join(dir, name))) + "  " + name;
  });
  writeFileSync(join(dir, "SHA256SUMS"), rows.join("\n") + "\n", { flag: "wx" });
  if (process.platform !== "win32") {
    execFileSync("shasum", ["-a", "256", "-c", "SHA256SUMS"], { cwd: dir, stdio: "inherit" });
  }
}

function main() {
  const { values } = parseArgs({ options: {
    tag: { type: "string" }, tagged: { type: "boolean" }, check: { type: "boolean" },
    notarize: { type: "boolean" }, build: { type: "string", default: "1" },
    "sources-only": { type: "boolean" },
  } });
  const version = read("cargo", "pkgid", "--locked", "-p", "terust").split(/[#@]/).at(-1);
  const tag = values.tag ?? "v" + version;
  checkVersion(version, tag, values.build);
  const notes = text("releases/" + tag + ".md").trim();
  requireThat(notes.startsWith("# Terust " + version + "\n"), "Write release notes for " + tag);
  requireThat(process.platform === "darwin" && process.arch === "arm64", "Requires Apple Silicon macOS");
  if (values.tagged) checkTag(tag);
  const identity = values.notarize ? process.env.TERUST_SIGN_IDENTITY : null;
  if (values.notarize) {
    requireThat(identity && identity !== "-" && process.env.TERUST_NOTARY_PROFILE,
      "Developer ID identity and notary profile are required");
  }
  if (values.check) return console.log(tag);
  const sourcesOnly = values["sources-only"];
  const dest = resolve("dist", sourcesOnly ? "prepared" : tag);
  requireThat(!existsSync(dest), "Release already exists. Move it aside before rebuilding.");
  mkdirSync("dist", { recursive: true });
  const work = mkdtempSync(resolve("dist", ".prepare-"));
  try {
    const stage = join(work, "image");
    const out = join(work, "assets");
    const app = join(stage, "Terust.app");
    mkdirSync(stage);
    mkdirSync(out);
    const manifest = process.env.TERUST_PREPARED_SHA256;
    if (sourcesOnly || !manifest) {
      projectSources(work, out, version, values.tagged);
      run("sh", "scripts/build-release-plugins.sh");
      for (const file of pluginInputs) {
        checkPrivatePaths(readFileSync(join("target/quickjs", file)), [process.cwd(), homedir(), "/Users", "/Volumes"]);
      }
      dependencySources(work, out, version);
    } else {
      const input = "dist/prepared";
      requireThat(process.env.GITHUB_ACTIONS === "true" &&
        digest(readFileSync(join(input, "SHA256SUMS"))) === manifest, "Invalid prepared sources");
      const files = ["THIRD-PARTY-NOTICES.txt", `Terust-${version}-source.tar.gz`, `Terust-${version}-crates.tar.gz`];
      verify(input, [...files, ...pluginInputs]);
      copyPluginInputs(input, "target/quickjs");
      for (const file of files) {
        copyFileSync(join(input, file), join(out, file));
      }
    }
    if (sourcesOnly) {
      copyPluginInputs("target/quickjs", out);
      checksums(out);
      renameSync(out, dest);
      return;
    }
    const flags = ["--remap-path-prefix=" + process.cwd() + "=/terust", "--remap-path-prefix=" + homedir() + "=/build"];
    const env = { ...process.env, TERUST_BUNDLE_DIR: stage, TERUST_BUILD_NUMBER: values.build,
      TERUST_DISTRIBUTION: "1", TERUST_PREPARED_PLUGINS: "1", CARGO_ENCODED_RUSTFLAGS: flags.join("\x1f") };
    delete env.RUSTFLAGS;
    delete env.TERUST_UPDATE_URL;
    execFileSync("./scripts/build-app.sh", ["--release"], { env, stdio: "inherit" });
    const notice = "THIRD-PARTY-NOTICES.txt";
    checkPrivatePaths(readFileSync(join(out, notice)), [homedir(), process.cwd()]);
    copyFileSync(join(out, notice), join(app, "Contents/Resources", notice));
    sign(app, true, identity);
    if (identity) {
      const zip = join(work, "signed.zip");
      run("ditto", "-c", "-k", "--keepParent", app, zip);
      notarize(zip, app);
    }
    symlinkSync("/Applications", join(stage, "Applications"));
    copyFileSync(join(app, "Contents/Resources/Terust.icns"), join(stage, ".VolumeIcon.icns"));
    run("SetFile", "-a", "C", stage);
    const dmg = join(out, `Terust-${version}-macOS-arm64${identity ? "" : "-adhoc"}.dmg`);
    run("hdiutil", "create", "-quiet", "-volname", "Terust", "-srcfolder", stage,
      "-fs", "HFS+", "-format", "UDZO", "-imagekey", "zlib-level=9", dmg);
    if (identity) {
      sign(dmg, false, identity);
      notarize(dmg, dmg);
    }
    verifyImage(dmg, version, values.build, Boolean(identity));
    const status = identity ? "Developer ID signed and notarized by Apple. / 已签名并通过 Apple 公证。"
      : "macOS ad hoc signature, no Apple notarization. / macOS 采用临时签名，未经 Apple 公证。";
    writeFileSync(join(out, "RELEASE-NOTES.md"), ["**" + status + "**",
      "macOS · arm64 · Build " + values.build, notes, ""].join("\n\n"));
    checksums(out);
    if (values.tagged) checkTag(tag);
    renameSync(out, dest);
    console.log("Verified", dest);
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
}

if (import.meta.main) {
  try { main(); } catch (error) {
    console.error("Release failed:", error.message);
    process.exitCode = 1;
  }
}
