import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";

// The workflow chooses the runner from the event, independently of this checkout.
const macos = "macos-arm64";
const jobs = [
  { os: macos, task: "clippy" },
  { os: macos, task: "test" },
  { os: macos, task: "bundle" },
  { os: "ubuntu-24.04", task: "clippy" },
  { os: "ubuntu-24.04", task: "test" },
  { os: "windows-2025", task: "clippy" },
  { os: "windows-2025", task: "test" },
];

// Only narrow the matrix for edits with known consumers. Renames appear as
// delete/add pairs, so removing a bundled document still exercises packaging.
export function matrix(diff) {
  if (!diff || !diff.endsWith("\0")) return jobs;
  const fields = diff.slice(0, -1).split("\0");
  const selected = new Set();
  for (let i = 0; i < fields.length; i += 2) {
    const file = fields[i + 1];
    if (fields[i] !== "M" || !file) return jobs;
    if (/^(?:(?:README(?:\.zh-CN)?|CONTRIBUTING|SECURITY|CHANGELOG|ROADMAP)\.md|(?:docs|releases)\/[\w.-]+\.md)$/.test(file)) continue;
    if (file.startsWith("sync-server/cloudflare/")) {
      selected.add(macos + "/test");
      selected.add("ubuntu-24.04/test");
      selected.add("windows-2025/test");
    } else if (file === "scripts/test-windows.ps1") {
      selected.add("windows-2025/test");
    } else if (file === "scripts/test-linux.sh") {
      selected.add("ubuntu-24.04/test");
    } else if (file === "scripts/build-app.sh" || file.startsWith("apps/desktop/macos/")) {
      selected.add(macos + "/bundle");
    } else {
      return jobs;
    }
  }
  return jobs.filter(({ os, task }) => selected.has(os + "/" + task));
}

export function changes({ GITHUB_EVENT_NAME, GITHUB_REF, PUSH_BASE, PR_BASE }) {
  // Compare the checked-out merge result to the PR base. Release tags, manual
  // runs, and missing or force-pushed bases always get the complete matrix.
  const base = GITHUB_EVENT_NAME === "pull_request" ? PR_BASE :
    GITHUB_EVENT_NAME === "push" && GITHUB_REF === "refs/heads/main" ? PUSH_BASE : "";
  if (!/^[a-f0-9]{40}$/.test(base) || /^0+$/.test(base)) return "";
  try {
    return execFileSync("git", ["diff", "--no-renames", "--name-status", "-z", base, "HEAD", "--"],
      { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
  } catch {
    console.warn("Could not compare revisions. Running all checks.");
    return "";
  }
}

if (fileURLToPath(import.meta.url) === process.argv[1]) {
  console.log("matrix=" + JSON.stringify(matrix(changes(process.env))));
}
