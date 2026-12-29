#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
app="${TERUST_BUNDLE_DIR:-target}/TerustGallery.app"
if [ -e "$app" ] || [ -L "$app" ]; then
    echo "Choose a new TERUST_BUNDLE_DIR to preserve the existing gallery." >&2
    exit 1
fi
cargo build --locked -p terust-ui-gallery --target-dir target --target wasm32-unknown-unknown --release
cargo build --locked -p terust --target-dir target --example ui_gallery --features plugins
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
install -m 755 target/debug/examples/ui_gallery "$app/Contents/MacOS/TerustGallery"
install -m 644 target/wasm32-unknown-unknown/release/terust_ui_gallery.wasm "$app/Contents/Resources/gallery.wasm"
install -m 644 apps/desktop/examples/ui_gallery/Info.plist "$app/Contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --strict "$app"
printf '%s\n' "$app"
