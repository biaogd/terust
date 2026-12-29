import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { build } from "esbuild";
import { parse } from "smol-toml";
import { solidPlugin } from "../cli/solid.mjs";

// Repository builds use workspace sources. Installed projects resolve npm packages.
export async function compile(folder: string, entry = "src/main.tsx") {
  const root = resolve(import.meta.dir, "..");
  const { outputFiles } = await build({
    entryPoints: [resolve(folder, entry)],
    bundle: true,
    minify: true,
    write: false,
    platform: "browser",
    target: "es2022",
    format: "iife",
    jsx: "automatic",
    jsxImportSource: "@terust/ui",
    tsconfigRaw: { compilerOptions: { jsx: "react-jsx" } },
    alias: {
      "@terust/solid/universal": resolve(root, "solid/universal.ts"),
      "@terust/solid": resolve(root, "solid/index.ts"),
      "@terust/ui/jsx-runtime": resolve(root, "ui/jsx-runtime.ts"),
    },
    nodePaths: [resolve(root, "node_modules")],
    define: { "process.env.NODE_ENV": '"production"' },
    plugins: [
      solidPlugin(root, resolve(root, "ui")),
      {
        name: "manifest",
        setup(api) {
          api.onLoad({ filter: /\.toml$/ }, ({ path }) => ({
            loader: "json",
            contents: JSON.stringify(parse(readFileSync(path, "utf8"))),
          }));
        },
      },
    ],
  });
  if (outputFiles.length !== 1 || outputFiles[0].contents.length > 1048576)
    throw Error("Invalid Solid bundle");
  return new Blob([outputFiles[0].contents]);
}
