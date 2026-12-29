import { build } from "esbuild";
import { runInNewContext } from "node:vm";
import { test } from "node:test";
import assert from "node:assert/strict";
import { once } from "node:events";
import { createInterface } from "node:readline";
import { execFileSync, spawn } from "node:child_process";
import { copyFileSync, cpSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

// Use the same Solid client for the universal renderer and the signals in its tests.
const renderer = await build({
  entryPoints: ["tests/renderer.ts"],
  tsconfigRaw: { compilerOptions: { jsx: "react-jsx" } },
  alias: { "@terust/ui/jsx-runtime": resolve("ui/jsx-runtime.ts") },
  bundle: true,
  platform: "browser",
  format: "esm",
  external: ["node:*"],
  write: false,
});
await import(
  "data:text/javascript;base64," + Buffer.from(renderer.outputFiles[0].contents).toString("base64")
);

test("install the npm tarballs and build TSX outside the checkout", async (t) => {
  const work = mkdtempSync(join(tmpdir(), "terust npm "));
  t.after(() => rmSync(work, { recursive: true, force: true }));
  const project = join(work, "counter");
  const run = (cwd, ...args) =>
    execFileSync(process.execPath, args, {
      cwd,
      encoding: "utf8",
      stdio: ["ignore", "pipe", "pipe"],
    });
  const cli = resolve("cli/terust.mjs");
  run(work, cli, "init", "counter", "--local", resolve("../dist/npm"));
  assert.throws(() => run(work, cli, "init", "counter"));
  assert.throws(() => run(work, cli, "init", "Bad-ID"));
  run(project, process.env.npm_execpath, "install", "--ignore-scripts", "--no-audit", "--no-fund");
  run(project, process.env.npm_execpath, "run", "build");
  const bin = join(project, "node_modules/@terust/cli/terust.mjs");
  const tsc = join(project, "node_modules/typescript/bin/tsc");
  const manifest = JSON.parse(readFileSync(join(project, "package.json"), "utf8"));
  assert.deepEqual(Object.keys(manifest.dependencies).sort(), ["@terust/solid", "solid-js"]);
  assert.deepEqual(readdirSync(join(project, "dist")).sort(), ["plugin.js", "plugin.toml"]);
  assert.match(readFileSync(join(project, "dist/plugin.js"), "utf8"), /terustDispatch/);
  assert.throws(() => run(work, bin, "init", "other", "--template", "unknown"));
  run(work, bin, "init", "explicit", "--template", "solid", "--local", resolve("../dist/npm"));
  assert.throws(() => run(work, bin, "init", "legacy", "--template", "tsx"));
  const bundle = readFileSync(join(project, "dist/plugin.js"), "utf8");
  assert.match(bundle, /Ryan Carniato/);
  const vm = { TextEncoder, TextDecoder };
  runInNewContext(bundle, vm);
  const frame = (...bytes) => {
    vm.terustDispatch(Uint8Array.from(bytes).buffer);
    return Buffer.from(vm.terustFlush()).toString("latin1");
  };
  assert.match(frame(0, 1, 88), /Clicks 0/); // Open("X")
  // Input with the first interactive token and a Press at (0, 0).
  assert.match(frame(2, 4, 1, 0, 0, 0, 0, ...Array(8).fill(0)), /Clicks 1/);
  assert.match(frame(2, 4, 1, 0, 0, 0, 0, ...Array(8).fill(0)), /Clicks 2/);
  const controls = await import(pathToFileURL(join(project, "node_modules/@terust/solid/dist/index.js")));
  assert.equal(typeof controls.render, "function");
  assert.equal(typeof controls.host.ssh.exec, "function");
  const expected = Object.keys(controls).filter((k) => /^[A-Z]/.test(k) && typeof controls[k] === "function");
  assert.equal(expected.length, 74); // 73 public controls and Native
  // Use the installed CLI for both an initial dev build and a source change.
  const watcher = spawn(process.execPath, [join(project, "node_modules/@terust/cli/terust.mjs"), "dev"], {
    cwd: project,
    stdio: ["ignore", "pipe", "inherit"],
  });
  const lines = createInterface({ input: watcher.stdout });
  try {
    const nextBuild = () => once(lines, "line", { signal: AbortSignal.timeout(20000) });
    await nextBuild();
    const rebuilt = nextBuild();
    copyFileSync(resolve("tests/solid.tsx"), join(project, "src/main.tsx"));
    await rebuilt;
  } finally {
    watcher.kill();
    lines.close();
  }
  run(project, tsc, "--noEmit");
  runInNewContext(readFileSync(join(project, "dist/plugin.js"), "utf8"), vm);
  const initial = frame(0, 1, 88);
  assert.match(initial, /Form first/);
  assert.match(initial, /Cell 1 first/);
  const updated = frame(2, 4, 1, 0, 0, 0, 0, ...Array(8).fill(0));
  for (const label of ["Form second", "Cell 1 second", "Query match", "Visible"]) {
    assert.ok(updated.includes(label), label);
  }
  for (const name of ["docker", "monitor", "tsx-gallery"]) {
    // Only the plugin and the scaffold's tsconfig may enter the temporary project.
    const src = resolve("../plugins", name);
    const dir = join(project, name);
    mkdirSync(dir);
    cpSync(join(src, "src"), join(dir, "src"), { recursive: true });
    copyFileSync(join(src, "plugin.toml"), join(dir, "plugin.toml"));
    if (name === "docker") copyFileSync(join(src, "plugin.d.toml.ts"), join(dir, "plugin.d.toml.ts"));
    copyFileSync(join(project, "tsconfig.json"), join(dir, "tsconfig.json"));
    run(dir, tsc, "--noEmit", "--skipLibCheck", "false");
    run(project, bin, "build", name, "--out-dir", "output");
    assert.deepEqual(readFileSync(join(dir, "output/plugin.toml")), readFileSync(join(dir, "plugin.toml")));
    const output = readFileSync(join(dir, "output/plugin.js"), "utf8");
    assert.match(output, /terustFlush/);
    runInNewContext(output, vm);
    const title = {
      docker: "Containers",
      monitor: "Linux server monitor",
      "tsx-gallery": "Service overview",
    };
    assert.ok(frame(0, 1, 88).includes(title[name]), name);
  }
});
