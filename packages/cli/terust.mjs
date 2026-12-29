#!/usr/bin/env node
import { copyFileSync, mkdirSync, readFileSync, realpathSync, writeFileSync } from "node:fs";
import { basename, join, resolve } from "node:path";
import { parseArgs } from "node:util";
import { build, context } from "esbuild";
import { parse } from "smol-toml";
import { solidPlugin } from "./solid.mjs";

const { version } = JSON.parse(readFileSync(new URL("./package.json", import.meta.url), "utf8"));
const validId = /^[a-z][a-z0-9-]{0,47}$/;
const help = `Terust plugin tools ${version}

  terust init <directory> [--template solid] [--local <tarball-directory>]
  terust build [directory] [--out-dir <directory>]
  terust dev [directory] [--out-dir <directory>]

Build writes dist/plugin.toml and dist/plugin.js. Dev watches for changes.
Install the output directory in Terust under Settings → Plugins.`;

function init(folder, local, template = "solid") {
  if (template !== "solid") throw Error("Expected --template solid");
  const id = basename(folder);
  if (!validId.test(id))
    throw Error("Use a lowercase project name starting with a letter (a-z, 0-9, -, max 48).");
  const filename = (name) => `terust-${name}-${version}.tgz`;
  const spec = (name) => (local ? "file:vendor/" + filename(name) : version);
  const project = {
    name: id,
    version: "0.1.0",
    private: true,
    type: "module",
    scripts: { check: "tsc --noEmit", build: "npm run check && terust build", dev: "terust dev" },
    dependencies: { "@terust/solid": spec("solid"), "solid-js": "1.9.21" },
    devDependencies: { "@terust/cli": spec("cli"), typescript: "5.9.3" },
  };
  // Read local packages before creating the project. Never overwrite an existing directory.
  const packages = ["solid", "cli"];
  const tarballs = local
    ? packages.map((name) => [filename(name), readFileSync(join(local, filename(name)))])
    : [];
  mkdirSync(folder);
  if (local) {
    mkdirSync(join(folder, "vendor"));
    for (const [name, bytes] of tarballs) writeFileSync(join(folder, "vendor", name), bytes);
  }
  mkdirSync(join(folder, "src"));
  writeFileSync(join(folder, "package.json"), JSON.stringify(project, null, 2) + "\n");
  writeFileSync(join(folder, ".gitignore"), "node_modules/\ndist/\n");
  writeFileSync(
    join(folder, "plugin.toml"),
    `id = "${id}"
name = "${id}"
version = "0.1.0"
abi = 9
runtime = "javascript"
permissions = ["theme"]
toolbar = true
`,
  );
  for (const file of ["main.tsx", "tsconfig.json", "README.md"]) {
    const source = "./template/" + file;
    copyFileSync(new URL(source, import.meta.url), join(folder, file === "main.tsx" ? "src" : "", file));
  }
  console.log("Created " + folder + "\nRun npm install and npm run build in this directory.");
}

function validate(manifest) {
  if (Buffer.byteLength(manifest) > 8192) throw Error("plugin.toml exceeds 8 KiB");
  const m = parse(manifest);
  if (
    m.runtime !== "javascript" ||
    ![8, 9].includes(m.abi) ||
    typeof m.id !== "string" ||
    !validId.test(m.id)
  )
    throw Error("Expected ABI 8 or 9, runtime = javascript and a valid plugin id");
  if (
    typeof m.name !== "string" ||
    !m.name.trim() ||
    typeof m.version !== "string" ||
    !Array.isArray(m.permissions)
  )
    throw Error("Expected name, version and permissions in plugin.toml");
  return m;
}

async function bundle(folder, out, watch) {
  const manifestPath = join(folder, "plugin.toml");
  if (out === folder) throw Error("Choose an output directory separate from the project.");
  let manifest;
  const options = {
    absWorkingDir: folder,
    // Track the manifest in watch mode even when the plugin does not import it.
    stdin: { contents: 'import "./plugin.toml"; import "./src/main.tsx";', resolveDir: folder },
    bundle: true,
    platform: "browser",
    format: "iife",
    target: "es2022",
    define: { "process.env.NODE_ENV": '"production"' },
    minify: true,
    write: false,
    logLevel: watch ? "info" : "silent",
    plugins: [
      solidPlugin(folder),
      {
        name: "terust",
        setup(api) {
          api.onLoad({ filter: /\.toml$/ }, ({ path }) => {
            const source = readFileSync(path, "utf8");
            if (path === manifestPath) manifest = source;
            const data = path === manifestPath ? validate(source) : parse(source);
            return { contents: JSON.stringify(data), loader: "json", watchFiles: [path] };
          });
          api.onEnd(({ errors, outputFiles }) => {
            if (errors.length) return;
            if (!manifest || outputFiles.length !== 1) throw Error("Expected one self-contained JS file.");
            const bytes = outputFiles[0].contents;
            if (!bytes.length || bytes.length > 1024 * 1024)
              throw Error("Expected 1 byte to 1 MiB of JavaScript.");
            mkdirSync(out, { recursive: true });
            writeFileSync(join(out, "plugin.js"), bytes);
            writeFileSync(join(out, "plugin.toml"), manifest);
            console.log(out + " (" + bytes.length + " bytes)");
          });
        },
      },
    ],
  };
  if (!watch) return build(options);
  const ctx = await context(options);
  await ctx.watch();
}

try {
  const {
    positionals: [command, dir, ...extra],
    values,
  } = parseArgs({
    allowPositionals: true,
    options: {
      help: { type: "boolean", short: "h" },
      version: { type: "boolean", short: "v" },
      local: { type: "string" },
      template: { type: "string" },
      "out-dir": { type: "string" },
    },
  });
  if (values.version) console.log(version);
  else if (values.help || !command) console.log(help);
  else if (extra.length) throw Error(help);
  else if (command === "init" && dir && !values["out-dir"]) init(resolve(dir), values.local, values.template);
  else if (["build", "dev"].includes(command) && !values.local && !values.template) {
    const folder = realpathSync(dir ?? ".");
    await bundle(folder, resolve(folder, values["out-dir"] ?? "dist"), command === "dev");
  } else throw Error(help);
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
