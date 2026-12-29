import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync } from "node:fs";
import { resolve } from "node:path";

process.chdir(import.meta.dirname);
const output = resolve("../dist/npm");
mkdirSync(output, { recursive: true });
const version = name => JSON.parse(readFileSync(name + "/package.json", "utf8")).version;
const packages = ["solid", "cli"];
if (packages.some(name => version(name) !== version("solid"))) throw Error("Use matching plugin package versions.");
for (const name of packages) {
  execFileSync(process.execPath, [
    process.env.npm_execpath, "pack", "--workspace", "@terust/" + name, "--pack-destination", output,
  ], { stdio: "inherit" });
}
console.log("Tarballs written to " + output);
