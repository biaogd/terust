// Run from the repository root with cargo-audit on PATH.
import { execFileSync, spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";

function cargo(...args) {
  return execFileSync("cargo", args, {
    encoding: "utf8",
    maxBuffer: 64 * 1024 * 1024,
    stdio: ["ignore", "pipe", "inherit"],
  });
}

for (const target of ["aarch64-apple-darwin", "x86_64-unknown-linux-gnu", "x86_64-pc-windows-msvc"]) {
  const production = cargo(
    "tree", "--locked", "--color", "never", "-p", "terust", "--features", "bundled-plugins", "--target", target,
    "--edges", "normal,build", "--prefix", "none", "--format", "{p}",
  );
  if (!/^terust v/m.test(production)) throw new Error("Missing desktop dependency graph for " + target);
  if (/^git2 v/m.test(production)) throw new Error("Review git2 in the application dependency graph for " + target);
}

// GPUI 0.2.2 test-support only calls Repository::init on temporary repositories.
// It does not read binary diffs via DiffBinaryFile::data (RUSTSEC-2026-0706).
// Keep these diagnostics visible and fail for other versions or advisories.
const testOnly = new Set(["RUSTSEC-2026-0183", "RUSTSEC-2026-0184", "RUSTSEC-2026-0706"]);
const audit = spawnSync("cargo", ["audit", "--json", "--deny", "yanked"], {
  encoding: "utf8",
  stdio: ["ignore", "pipe", "inherit"],
});
if (audit.error) throw audit.error;
if (!audit.stdout) throw new Error("cargo audit did not produce a report");
const report = JSON.parse(audit.stdout);
for (const { advisory, package: pkg } of report.vulnerabilities.list) {
  console.error(advisory.id, pkg.name, pkg.version, advisory.title);
}
for (const { package: pkg } of report.warnings.yanked ?? []) {
  console.error("Yanked crate", pkg.name, pkg.version);
}
if (audit.status !== 0 || report.vulnerabilities.count !== 0 || report.warnings.yanked?.length) {
  throw new Error("RustSec audit failed");
}
for (const [kind, entries] of Object.entries(report.warnings)) {
  for (const { advisory, package: pkg } of entries) {
    console.warn(kind, advisory.id, pkg.name, pkg.version, advisory.title);
    if (kind === "unmaintained") continue;
    if (kind === "unsound" && pkg.name === "git2" && pkg.version === "0.20.4" &&
        testOnly.has(advisory.id)) continue;
    throw new Error("Unreviewed RustSec warning " + advisory.id);
  }
}

const { packages } = JSON.parse(cargo("metadata", "--locked", "--format-version", "1"));
const rows = [];
for (const pkg of packages) {
  const { name, version, license, source } = pkg;
  if (!source) {
    if (license !== "GPL-3.0-only") throw new Error("Check workspace license for " + name);
    continue;
  }
  if (source !== "registry+https://github.com/rust-lang/crates.io-index" || !license) {
    throw new Error("Review package source and license for " + name);
  }
  rows.push(`| [${name}](https://crates.io/crates/${name}/${version}) | ${version} | \`${license}\` |`);
}
if (process.argv.includes("--print-inventory")) {
  console.log(rows.join("\n"));
} else {
  const doc = readFileSync("THIRD_PARTY.md", "utf8");
  const listed = doc.split("\n").filter(line => line.startsWith("| ["));
  if (!doc.includes(`**${rows.length} external Rust package versions**`) ||
      rows.sort().join("\n") !== listed.sort().join("\n")) {
    throw new Error("Review changes to THIRD_PARTY.md with --print-inventory");
  }
  console.log("Checked RustSec and license inventory for", rows.length, "crate versions");
}
