import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { checkPrivatePaths, checkVersion, checksums, verify } from "./release.mjs";
import { buildGraph, copyPluginInputs, pluginInputs, screenshots } from "./release-sources.mjs";

function ensure(ok, message) {
  if (!ok) throw new Error(message);
}

export function files(version, kind, mode = "preview") {
  checkVersion(version, "v" + version, "1");
  ensure(["preview", "notarized"].includes(mode), "Unknown signing mode");
  const prefix = "Terust-" + version;
  const sources = [prefix + "-source.tar.gz", prefix + "-crates.tar.gz", "THIRD-PARTY-NOTICES.txt"];
  switch (kind) {
    case "prepared": return [...sources, ...pluginInputs];
    case "macos": return [...sources, "RELEASE-NOTES.md",
      prefix + "-macOS-arm64" + (mode === "preview" ? "-adhoc" : "") + ".dmg"];
    case "linux": return [prefix + "-Linux-amd64.deb", prefix + "-Linux-amd64.tar.gz"];
    case "win32": return [prefix + "-Windows-x64-Setup.exe"];
    default: throw new Error("Unknown platform");
  }
}

export function assemble(root, version, mode) {
  const out = join(root, "combined");
  const kinds = ["macos", "win32", "linux"];
  for (const kind of kinds) verify(join(root, kind), files(version, kind, mode));
  mkdirSync(out);
  for (const kind of kinds) {
    for (const name of files(version, kind, mode)) copyFileSync(join(root, kind, name), join(out, name));
  }
  const notes = join(out, "RELEASE-NOTES.md");
  writeFileSync(notes, "Windows and Linux installers are unsigned. " +
    "Windows 与 Linux 安装包未签名。\n\n" +
    "On Linux x86_64 with glibc 2.39+, extract `Terust-" + version + "-Linux-amd64.tar.gz` " +
    "and run `./bin/terust` from the extracted folder. " +
    "Linux 通用包解压后，在解压目录运行 `./bin/terust`。\n\n" + readFileSync(notes, "utf8"));
  checksums(out);
  verify(out, kinds.flatMap(kind => files(version, kind, mode)));
}

function stage(version, kind) {
  const win = kind === "win32";
  const target = win ? "x86_64-pc-windows-msvc" : "x86_64-unknown-linux-gnu";
  const cargo = (...args) => execFileSync("cargo", args, { encoding: "utf8" }).trim();
  ensure(cargo("pkgid", "--locked", "-p", "terust").split(/[#@]/).at(-1) === version, "Cargo version mismatch");
  const input = "dist/prepared";
  verify(input, files(version, "prepared"));
  copyPluginInputs(input, "target/quickjs");
  const name = `Terust-${version}-crates`;
  const entries = new Set(execFileSync("tar", ["-tzf", join(input, name + ".tar.gz")],
    { encoding: "utf8" }).trim().split(/\r?\n/));
  const local = new Set(JSON.parse(cargo("metadata", "--no-deps", "--format-version", "1", "--locked"))
    .packages.map(p => p.name + " v" + p.version));
  for (const pkg of buildGraph(target)) {
    ensure(local.has(pkg) || entries.has(name + "/" + pkg.replace(" v", "-") + ".crate"),
      "Native dependency missing from sources: " + pkg);
  }
  const exe = win ? "terust.exe" : "terust";
  const flags = [process.cwd(), homedir()].map((path, i) =>
    "--remap-path-prefix=" + path + (i ? "=/build" : "=/terust"));
  if (win) flags.push(...flags.map(flag => flag.replaceAll("\\", "/")));
  const env = { ...process.env, TERUST_DISTRIBUTION: "1", CARGO_ENCODED_RUSTFLAGS: flags.join("\x1f") };
  // Tree-sitter's C assertions embed __FILE__ independently of rustc.
  // Keep the assertions and map those paths with the native C compiler.
  if (win) {
    env.CC_x86_64_pc_windows_msvc = "clang-cl";
    env.CXX_x86_64_pc_windows_msvc = "clang-cl";
  }
  const maps = flags.map(flag => flag.replace("--remap-path-prefix=",
    win ? "/clang:-ffile-prefix-map=" : "-ffile-prefix-map=")).join(" ");
  for (const key of ["CFLAGS", "CXXFLAGS"]) env[key] = [env[key], maps].filter(Boolean).join(" ");
  delete env.TERUST_UPDATE_URL;
  delete env.RUSTFLAGS;
  // Explicit --target exempts host build scripts and procedural macros from
  // RUSTFLAGS. Use the native toolchain and link the icon only into the app.
  ensure(execFileSync("rustc", ["-vV"], { encoding: "utf8" }).split(/\r?\n/).includes("host: " + target),
    "Use the native " + target + " toolchain");
  const args = ["rustc", "--locked", "--release", "--features", "bundled-plugins", "-p", "terust", "--bin", "terust", "--target-dir", "target"];
  if (win) args.push("--", "-C", "link-arg=" + resolve("dist/terust.res"));
  execFileSync("cargo", args, { env, stdio: "inherit" });
  const binary = join("target", "release", exe);
  const stage = "dist/stage";
  mkdirSync(stage);
  mkdirSync(join(stage, "bin"));
  const installed = join(stage, "bin", exe);
  copyFileSync(binary, installed);
  if (!win) execFileSync("strip", ["--strip-unneeded", installed]);
  checkPrivatePaths(readFileSync(installed), [process.cwd(), homedir()]);
  const resources = join(stage, "Resources");
  for (const file of ["LICENSE", "README.md", "README.zh-CN.md", "CHANGELOG.md", "CONTRIBUTING.md",
    "SECURITY.md", "THIRD_PARTY.md", "apps/desktop/macos/Terust.png", "docs/guide.md",
    "docs/guide.zh-CN.md", "docs/mcp.md", "docs/mcp.en.md", "docs/sync.md", "docs/sync-design.md",
    "docs/release.md", ...screenshots]) {
    mkdirSync(dirname(join(resources, file)), { recursive: true });
    copyFileSync(file, join(resources, file));
  }
  copyFileSync("CHANGELOG.md", join(resources, "ROADMAP.md"));
  copyFileSync(join(input, "QuickJS-LICENSE.txt"), join(resources, "QuickJS-LICENSE.txt"));
  copyFileSync(join(input, "THIRD-PARTY-NOTICES.txt"), join(resources, "THIRD-PARTY-NOTICES.txt"));
  mkdirSync("dist/native");
}

if (import.meta.main) {
  const [action, tag, mode] = process.argv.slice(2);
  const version = tag.slice(1);
  checkVersion(version, tag, "1");
  const kind = process.platform;
  if (action === "assemble") assemble("incoming", version, mode);
  else {
    ensure(["win32", "linux"].includes(kind) && process.arch === "x64", "Requires a native x64 runner");
    if (action === "stage") stage(version, kind);
    else if (action === "seal") {
      const expected = files(version, kind);
      checksums("dist/native");
      verify("dist/native", expected);
      renameSync("dist/native", "dist/" + kind);
    } else throw new Error("Unknown packaging action");
  }
}
