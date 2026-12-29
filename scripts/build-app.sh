#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
case "$#:${1-}" in
    0:) profile=debug; app=target/Terust.app ;;
    1:--release) profile=release; app=target/release/Terust.app ;;
    *) echo "Usage: $0 [--release]" >&2; exit 2 ;;
esac
if [ -n "${TERUST_BUNDLE_DIR:-}" ]; then
    app="$TERUST_BUNDLE_DIR/Terust.app"
    if [ -e "$app" ] || [ -L "$app" ]; then
        echo "The staging folder must not contain an existing app." >&2
        exit 1
    fi
fi
build=${TERUST_BUILD_NUMBER:-1}
case "$build" in
    0*|*[!0-9]*|?????*) echo "Expected a build number from 1 to 9999." >&2; exit 2 ;;
esac
if [ "${TERUST_JS2:-0}" = 1 ]; then
    set -- "$@" --features js2
fi
if [ "$profile" = release ]; then
    if [ "${TERUST_PREPARED_PLUGINS:-0}" != 1 ]; then
        sh scripts/build-release-plugins.sh
    fi
    set -- "$@" --features bundled-plugins
elif [ "${TERUST_QUICKJS:-0}" = 1 ]; then
    sh runtimes/quickjs/build.sh
    set -- "$@" --features quickjs
elif [ "${TERUST_PLUGINS:-0}" = 1 ]; then
    set -- "$@" --features plugins
fi
cargo build --locked -p terust --bin terust --target-dir target "$@"
work=$(mktemp -d target/terust-icon.XXXXXXXX)
trap 'rm -rf "$work"' EXIT
icons="$work/Terust.iconset"
mkdir "$icons"
for size in 16 32 128 256 512; do
    for scale in 1 2; do
        pixels=$((size * scale))
        suffix=
        if [ "$scale" = 2 ]; then suffix=@2x; fi
        sips -z "$pixels" "$pixels" apps/desktop/macos/Terust.png \
            --out "$icons/icon_${size}x${size}${suffix}.png" >/dev/null
    done
done
iconutil -c icns "$icons" -o "$work/Terust.icns"
mkdir -p "$app/Contents/MacOS"
resources="$app/Contents/Resources"
# Only ship reviewed guides and images. Reference captures stay in the development tree.
mkdir -p "$resources/docs/screenshots" "$resources/apps/desktop/macos"
if [ "$profile" = release ]; then
    cp target/quickjs/QuickJS-LICENSE.txt "$resources/"
elif [ "${TERUST_QUICKJS:-0}" = 1 ]; then
    cp target/quickjs/quickjs-2025-09-13/LICENSE "$resources/QuickJS-LICENSE.txt"
else
    rm -f "$resources/QuickJS-LICENSE.txt"
fi
cp README.md README.zh-CN.md CHANGELOG.md CONTRIBUTING.md LICENSE THIRD_PARTY.md SECURITY.md \
    "$work/Terust.icns" "$resources/"
cp apps/desktop/macos/Terust.png "$resources/apps/desktop/macos/"
cp docs/guide.md docs/guide.zh-CN.md docs/sync.md docs/sync-design.md docs/mcp.md docs/mcp.en.md docs/release.md \
    "$resources/docs/"
for view in terminal hosts forwarding snippets agents activity; do
    cp "docs/screenshots/$view.jpg" "$resources/docs/screenshots/"
done
# The Settings window looks for ROADMAP.md. Bundle only the public release notes.
cp CHANGELOG.md "$resources/ROADMAP.md"
install -m 755 "target/$profile/terust" "$app/Contents/MacOS/Terust"
if [ "$profile" = release ]; then
    strip -x "$app/Contents/MacOS/Terust"
fi
cp apps/desktop/macos/Info.plist "$app/Contents/Info.plist"
package_id=$(cargo pkgid --locked -p terust)
version=${package_id##*#}
version=${version##*@}
/usr/bin/plutil -replace CFBundleShortVersionString -string "${version%%-*}" "$app/Contents/Info.plist"
/usr/bin/plutil -replace CFBundleVersion -string "$build" "$app/Contents/Info.plist"
/usr/bin/plutil -replace TerustVersion -string "$version" "$app/Contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --strict "$app"
case "$app" in
    /*) printf '%s\n' "$app" ;;
    *) printf '%s\n' "$PWD/$app" ;;
esac
