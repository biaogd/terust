#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
cargo build --locked --release --target-dir target --target wasm32-unknown-unknown \
    -p terust-session-info -p terust-ui-gallery
for name in session-info ui-gallery; do
    crate=$(printf '%s' "$name" | tr - _)
    folder="target/plugins/$name"
    mkdir -p "$folder"
    install -m 644 "plugins/$name/plugin.toml" "$folder/plugin.toml"
    install -m 644 "target/wasm32-unknown-unknown/release/terust_$crate.wasm" "$folder/plugin.wasm"
done
