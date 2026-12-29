import { execFileSync } from "node:child_process";
import { copyFileSync, rmSync } from "node:fs";
import { createRequire } from "node:module";
import { build } from "esbuild";

const require = createRequire(import.meta.url);
process.chdir(import.meta.dirname);
rmSync("dist", { recursive: true, force: true });
execFileSync(process.execPath, [require.resolve("typescript/bin/tsc"), "-p", "tsconfig.build.json"], {
  stdio: "inherit",
});
// Split a single build so subpath imports share the renderer, theme and host queue.
await build({
  entryPoints: {
    index: "index.ts",
    "jsx-runtime": "jsx-runtime.ts",
    universal: "universal.ts",
  },
  external: ["solid-js"],
  tsconfig: "../tsconfig.json",
  target: "es2022",
  platform: "neutral",
  format: "esm",
  splitting: true,
  bundle: true,
  outdir: "dist",
});
copyFileSync("../../LICENSE", "dist/LICENSE");
