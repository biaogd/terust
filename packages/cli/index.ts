import { resolve } from "node:path";
import { compile } from "../compiler";

const [command, dir] = Bun.argv.slice(2);
if (command !== "build" || !dir) throw Error("Usage: bun packages/cli/index.ts build <plugin directory>");
const folder = resolve(dir);
const manifest = await Bun.file(resolve(folder, "plugin.toml")).text();
const info = Bun.TOML.parse(manifest) as Record<string, unknown>;
if (
  info.runtime !== "javascript" ||
  (info.abi !== 8 && info.abi !== 9) ||
  typeof info.id !== "string" ||
  !/^[a-z][a-z0-9-]{0,47}$/.test(info.id)
)
  throw Error("Expected ABI 8 or 9, runtime = javascript and a valid plugin id");
const output = resolve(import.meta.dir, "../../target/plugins", info.id);
const js = await compile(folder);
await Bun.write(resolve(output, "plugin.js"), js);
await Bun.write(resolve(output, "plugin.toml"), manifest);
console.log(output + " (" + js.size + " bytes)");
