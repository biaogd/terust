import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, lstatSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";

export const digest = bytes => createHash("sha256").update(bytes).digest("hex");
// Portable inputs are verified by the prepared manifest before native builds.
export const pluginInputs = ["quickjs.wasm", "QuickJS-LICENSE.txt", "bundled-plugins.json"];
export function copyPluginInputs(from, to) {
  mkdirSync(to, { recursive: true });
  for (const file of pluginInputs) copyFileSync(join(from, file), join(to, file));
}
const targets = ["aarch64-apple-darwin", "x86_64-unknown-linux-gnu", "x86_64-pc-windows-msvc"];
const run = (cmd, args) => execFileSync(cmd, args, {
  encoding: "utf8", maxBuffer: 64 * 1024 * 1024, stdio: ["ignore", "pipe", "inherit"],
});

export const screenshots = ["terminal", "hosts", "forwarding", "snippets", "agents", "activity"]
  .map(name => `docs/screenshots/${name}.jpg`);

// Include the complete public project, never the development comparison archive.
export function sourceFile(file) {
  if (file === "scripts/update-public.hex" || file === "scripts/sign-update.mjs") return true;
  if (file.split("/").some(p => !p || p === "." || p === "..")) return false;
  return /^(?:Cargo\.(?:toml|lock)|LICENSE|\.gitignore|(?:README(?:\.zh-CN)?|CHANGELOG|CONTRIBUTING|SECURITY|THIRD_PARTY)\.md)$/.test(file)
    || /^\.github\/(?:dependabot|workflows\/(?:ci|release))\.yml$/.test(file)
    || /^(?:apps\/desktop|crates\/[a-z-]+)\/(?:Cargo\.toml|build\.rs|(?:src|tests|migrations)\/[\w/-]+\.(?:rs|sql))$/.test(file)
    || /^apps\/desktop\/macos\/(?:Info\.plist|Terust\.png)$/.test(file)
    || /^scripts\/(?:release-assets\.mjs|archive-linux\.sh|package-linux\.sh|package-windows\.ps1|terust\.iss)$/.test(file)
    || /^docs\/(?:architecture|guide(?:\.zh-CN)?|mcp(?:\.en)?|sync(?:-design)?|release)\.md$/.test(file)
    || /^crates\/plugin-protocol\/examples\/typescript\.rs$/.test(file)
    || /^apps\/desktop\/examples\/(?:docker_ui|ui_gallery)\/(?:Info\.plist|(?:demo\/)?\w+\.rs)$/.test(file)
    || /^plugins\/(?:session-info|ui-gallery)\/(?:Cargo\.toml|plugin\.toml|src\/lib\.rs)$/.test(file)
    || /^plugins\/(?:docker|monitor|tsx-gallery)\/(?:README\.md|plugin\.toml|plugin\.d\.toml\.ts|tsconfig\.json|(?:src|tests)\/[\w.-]+\.(?:tsx?|json))$/.test(file)
    || /^plugins\/monitor\/(?:bench\.sh|bench\/(?:Cargo\.(?:toml|lock)|src\/(?:main|docker)\.rs|tests\/solid\.rs|solid-history\.md|(?:results|refresh|epoch)\.jsonl))$/.test(file)
    || /^packages\/(?:tsconfig\.json|tests\/plugin\.toml|(?:cli|compiler|host|protocol|solid|tests(?:\/src)?|ui)\/[\w.-]+\.tsx?)$/.test(file)
    || /^packages\/(?:package(?:-lock)?\.json|pack\.mjs|tests\/npm-smoke\.mjs)$/.test(file)
    || /^packages\/(?:solid|cli)\/(?:package\.json|README\.md)$/.test(file)
    || /^packages\/solid\/(?:tsconfig\.build\.json|build\.mjs)$/.test(file)
    || /^packages\/cli\/(?:terust\.mjs|solid\.mjs|template\/(?:main\.tsx|tsconfig\.json|README\.md))$/.test(file)
    || /^runtimes\/quickjs\/(?:Cargo\.(?:toml|lock)|src\/lib\.rs|bridge\.c|build\.(?:rs|sh))$/.test(file)
    || /^scripts\/build-(?:release-plugins|plugin-examples|ui-gallery)\.sh$/.test(file)
    || /^docs\/(?:plugin-(?:host|ui|tsx|runtime-benchmark)|server-monitor|docker-plugin)\.md$/.test(file)
    || screenshots.includes(file)
    || /^scripts\/(?:about\.toml|build-app\.sh|check-dependencies\.mjs|ci-matrix\.mjs|release(?:-sources|\.test)?\.mjs|sign-macos\.sh|test-(?:linux|workspace)\.sh|test-windows\.ps1)$/.test(file)
    || /^releases\/v[0-9.]+(?:-(?:alpha|beta|rc)\.\d+)?\.md$/.test(file)
    || /^sync-server\/cloudflare\/(?:package(?:-lock)?\.json|wrangler\.jsonc|(?:setup|setup-path|test|worker)\.mjs|migrations\/[\w-]+\.sql)$/.test(file);
}

function archive(folder, name, destination) {
  execFileSync("/usr/bin/tar", [
    "--no-mac-metadata", "--no-xattrs", "--no-acls", "--uid", "0", "--gid", "0",
    "--uname", "root", "--gname", "wheel", "-czf", destination, "-C", folder, name,
  ], { env: { ...process.env, COPYFILE_DISABLE: "1" }, stdio: "inherit" });
}

export function sourcePaths(tagged, root = process.cwd()) {
  const list = (...args) => run("git", ["-C", root, "ls-files", "-z", ...args]).split("\0").filter(Boolean);
  const files = list("--cached", "--others", "--exclude-standard");
  if (tagged) return files;
  // The index still lists the old filename after an unstaged move.
  const removed = new Set(list("--deleted"));
  return files.filter(file => !removed.has(file));
}

export function projectSources(work, out, version, tagged) {
  const name = `Terust-${version}`;
  const files = sourcePaths(tagged);
  if (!files.includes("Cargo.lock") || !files.includes("apps/desktop/src/main.rs")) {
    throw new Error("Run from a Git checkout with the complete source tree");
  }
  const localDev = !tagged && files.includes("AGENTS.md");
  for (const file of files) {
    if (file === "ROADMAP.md" && localDev) continue;
    if (file !== "ROADMAP.md" && !sourceFile(file)) {
      if (!tagged && /^(?:AGENTS\.md$|scripts\/compare-hosts\.sh$|docs\/(?:parity|acceptance)\/)/.test(file)) continue;
      // Design drafts are not part of the desktop build.
      if (!tagged && /^docs\/(?:prototypes\/[\w-]+\.html|systemd-plugin\.md)$/.test(file)) continue;
      throw new Error("Unreviewed release source path: " + file);
    }
    if (!lstatSync(file).isFile()) throw new Error("Expected regular file: " + file);
    const dest = join(work, name, file);
    mkdirSync(dirname(dest), { recursive: true });
    copyFileSync(file, dest);
  }
  if (localDev) copyFileSync("CHANGELOG.md", join(work, name, "ROADMAP.md"));
  archive(work, name, join(out, name + "-source.tar.gz"));
}

export function buildGraph(target) {
  return run("cargo", ["tree", "--locked", "--offline", "--target", target,
    "-p", "terust", "--features", "bundled-plugins", "-e", "normal,build", "--prefix", "none", "--color", "never", "--format", "{p}"])
    .trim().split(/\r?\n/).map(line => line.split(" (")[0]);
}

// Cargo evaluates build dependencies on the host. Keep the full multi-target
// license graph and check each native runner against the archive separately.
export function dependencySources(work, out, version) {
  const about = run("cargo", ["about", "--version"]).trim();
  if (about !== "cargo-about 0.9.3") throw new Error("Install cargo-about 0.9.3");
  const report = JSON.parse(run("cargo", ["about", "generate", "--frozen", "--fail", "--features", "terust/bundled-plugins",
    "--config", "scripts/about.toml", "--format", "json"]));
  const required = new Set(targets.flatMap(buildGraph));
  const checksums = new Map();
  for (const item of readFileSync("Cargo.lock", "utf8").split("[[package]]")) {
    const field = name => item.match(new RegExp("^" + name + ' = "([^"]+)"', "m"))?.[1];
    if (field("checksum")) checksums.set(field("name") + "-" + field("version"), field("checksum"));
  }
  const name = `Terust-${version}-crates`;
  const dir = join(work, name);
  mkdirSync(dir);
  const label = pkg => pkg.name + " v" + pkg.version;
  const sections = ["Terust " + version + " · Third-party notices · " + targets.join(", ")];
  copyFileSync("target/quickjs/quickjs.tar.xz", join(dir, "quickjs-2025-09-13-2.tar.xz"));
  sections.push("QuickJS 2025-09-13\n\n" + readFileSync("target/quickjs/QuickJS-LICENSE.txt", "utf8"));
  const licensed = new Set();
  for (const license of report.licenses) {
    if (!license.text.trim()) throw new Error("Empty license text: " + license.id);
    const packages = license.used_by.map(entry => label(entry.crate)).sort();
    for (const pkg of packages) licensed.add(pkg);
    sections.push([license.name + " (" + license.id + ")", packages.join(", "), license.text].join("\n\n"));
  }

  for (const { package: pkg } of report.crates) {
    required.delete(label(pkg));
    if (!licensed.has(label(pkg))) throw new Error("No license for " + label(pkg));
    if (!pkg.source) continue;
    const base = pkg.name + "-" + pkg.version;
    const root = dirname(pkg.manifest_path);
    const cache = dirname(root).replace("/registry/src/", "/registry/cache/");
    const bytes = readFileSync(join(cache, base + ".crate"));
    if (digest(bytes) !== checksums.get(base)) throw new Error("Unverified crate source: " + base);
    writeFileSync(join(dir, base + ".crate"), bytes);
    for (const file of readdirSync(root).sort()) {
      if (!/^(?:notice|copyright|license(?:-boringssl|-other-bits|-whatwg))(?:\.(?:md|txt))?$/i.test(file)) continue;
      if (lstatSync(join(root, file)).isFile()) sections.push(base + "/" + file + "\n" + readFileSync(join(root, file), "utf8"));
    }
  }
  if (required.size) throw new Error("Missing licenses: " + [...required].join(", "));
  archive(work, name, join(out, name + ".tar.gz"));
  const notices = sections.join("\n\n" + "=".repeat(72) + "\n\n") + "\n";
  writeFileSync(join(out, "THIRD-PARTY-NOTICES.txt"), notices);
  console.log("Included license texts and", readdirSync(dir).length, "verified dependency archives");
}
