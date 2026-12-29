import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join, sep } from "node:path";

export function solidPlugin(folder, nativeDir) {
  return {
    name: "terust-solid",
    setup(api) {
      const require = createRequire(join(folder, "package.json"));
      const solid = dirname(require.resolve("solid-js/package.json"));
      const license = readFileSync(join(solid, "LICENSE"), "utf8").trim();
      api.initialOptions.banner = { js: "/*! solid-js\n" + license + "\n*/" };
      api.onLoad({ filter: /\.[jt]sx$/ }, async ({ path }) => {
        if (path.includes("/node_modules/") || path.includes("\\node_modules\\")) return;
        const source = readFileSync(path, "utf8");
        if (nativeDir && path.startsWith(nativeDir + sep)) return;
        const [{ transformAsync }, { default: preset }, { default: typescript }] = await Promise.all([
          import("@babel/core"),
          import("babel-preset-solid"),
          import("@babel/plugin-transform-typescript"),
        ]);
        const result = await transformAsync(source, {
          filename: path,
          babelrc: false,
          configFile: false,
          plugins: [[typescript, { isTSX: true, onlyRemoveTypeImports: true }]],
          presets: [[preset, { generate: "universal", moduleName: "@terust/solid/universal" }]],
        });
        return { contents: result.code, loader: "js", watchFiles: [path] };
      });
    },
  };
}
