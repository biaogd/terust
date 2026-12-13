#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
case "$#:${1-}" in
    0:) profile=debug; app=target/Terust.app ;;
    1:--release) profile=release; app=target/release/Terust.app ;;
    *) echo "Usage: $0 [--release]" >&2; exit 2 ;;
esac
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
mkdir -p "$app/Contents/Resources"
cp README.md LICENSE THIRD_PARTY.md SECURITY.md "$work/Terust.icns" "$app/Contents/Resources/"
# The Settings window looks for ROADMAP.md. Bundle only the public release notes.
cp CHANGELOG.md "$app/Contents/Resources/ROADMAP.md"
install -m 755 "target/$profile/terust" "$app/Contents/MacOS/Terust"
if [ "$profile" = release ]; then
    strip -x "$app/Contents/MacOS/Terust"
fi
cp apps/desktop/macos/Info.plist "$app/Contents/Info.plist"
package_id=$(cargo pkgid -p terust)
version=${package_id##*#}
version=${version##*@}
/usr/bin/plutil -replace CFBundleShortVersionString -string "$version" "$app/Contents/Info.plist"
codesign --force --sign - "$app"
printf '%s\n' "$PWD/$app"
