#!/bin/sh
set -eu
cd "$(dirname "$0")"
work="$PWD/../../target/quickjs"
mkdir -p "$work"
archive="$work/quickjs.tar.xz"
hash=996c6b5018fc955ad4d06426d0e9cb713685a00c825aa5c0418bd53f7df8b0b4
if ! test -f "$archive" || ! printf '%s  %s\n' "$hash" "$archive" | shasum -a 256 -c -; then
    curl -fLsS --retry 3 https://bellard.org/quickjs/quickjs-2025-09-13-2.tar.xz -o "$archive"
    printf '%s  %s\n' "$hash" "$archive" | shasum -a 256 -c -
fi
tar xf "$archive" -C "$work"
export QJS_SRC="$work/quickjs-2025-09-13"
# Keep the portable runtime independent of the desktop profile and strip
# local paths before the same Wasm input is distributed to native builders.
cargo rustc --locked --manifest-path Cargo.toml --target-dir "$work/build" --release \
    --target wasm32-unknown-unknown --lib -- \
    --remap-path-prefix="$HOME=/build" --remap-path-prefix="$(pwd -P)=/terust/runtimes/quickjs"
install -m 644 "$work/build/wasm32-unknown-unknown/release/terust_quickjs.wasm" "$work/quickjs.wasm"
printf '%s\n' "$work/quickjs.wasm"
