#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
# Build the portable inputs once. Each platform compiles the engine with its
# own Wasmtime build. Never scan target/plugins for things to ship.
sh runtimes/quickjs/build.sh
install -m 644 target/quickjs/quickjs-2025-09-13/LICENSE target/quickjs/QuickJS-LICENSE.txt
if ! test -d packages/node_modules/babel-preset-solid; then
    npm ci --prefix packages --ignore-scripts --no-audit --no-fund
fi
bun packages/cli/bundle.ts
