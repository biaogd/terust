# @terust/cli

Create and build SolidJS plugins for Terust using Node.js 20.19+ and npm. Put the matching @terust/cli and @terust/solid tarballs in one directory.

```sh
npm exec --yes --package=./terust-cli-0.3.0.tgz -- terust init my-plugin --local .
cd my-plugin
npm install
npm run build
```

When both packages are available in your registry, use `npx @terust/cli@0.3.0 init my-plugin`. Solid is the only template. The CLI also accepts `--template solid`. Keep the generated TSX configuration to use Solid's universal transform and the native Terust components.

Run `npm run dev` to watch for source changes. Use `terust build [directory] --out-dir output` to change the output directory relative to the project. The bundle must run in QuickJS without Node.js or browser APIs and fit within 1 MiB.

Install the entire dist directory in **Settings → Plugins → Install or upgrade…** in a Terust build with QuickJS and ABI 9. The watcher only rebuilds the local files. Increase the version in plugin.toml before upgrading the installed copy.
