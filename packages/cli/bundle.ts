import { resolve } from "node:path";
import { compile } from "../compiler";

// Explicit distribution list. Development examples and old artifacts stay out.
const packages = [];
for (const [id, previous_id] of [
  ["docker", "docker-tsx"],
  ["monitor", "monitor-tsx"],
] as const) {
  const folder = resolve(import.meta.dir, "../../plugins", id);
  const manifest = await Bun.file(resolve(folder, "plugin.toml")).text();
  const info = Bun.TOML.parse(manifest);
  if (info.id !== id || info.runtime !== "javascript" || ![8, 9].includes(info.abi))
    throw Error("Invalid bundled plugin " + id);
  const script = await compile(folder);
  packages.push({ manifest, script: await script.text(), previous_id });
  console.log("Bundling", id, info.version, script.size, "bytes");
}
await Bun.write(resolve(import.meta.dir, "../../target/quickjs/bundled-plugins.json"), JSON.stringify(packages));
