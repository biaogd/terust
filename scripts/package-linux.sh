#!/usr/bin/env bash
set -euo pipefail
tag=${1:?Expected version tag}
version=${tag#v}
node scripts/release-assets.mjs stage "$tag"
deb_version=${version/-/\~}
deb="dist/native/Terust-$version-Linux-amd64.deb"
root=dist/debian
mkdir -p "$root"/{DEBIAN,usr/bin,usr/lib,usr/share/applications,usr/share/doc/terust,usr/share/icons/hicolor/512x512/apps}
mv dist/stage "$root/usr/lib/terust"
app="$root/usr/lib/terust"
ln -s ../lib/terust/bin/terust "$root/usr/bin/terust"
install -m644 LICENSE "$root/usr/share/doc/terust/copyright"
convert apps/desktop/macos/Terust.png -resize 512x512 "$root/usr/share/icons/hicolor/512x512/apps/dev.terust.desktop.png"
desktop="$root/usr/share/applications/dev.terust.desktop.desktop"
cat > "$desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=Terust
Comment=SSH and SFTP client
Exec=/usr/bin/terust
Icon=dev.terust.desktop
Terminal=false
Categories=Network;RemoteAccess;
StartupWMClass=dev.terust.desktop
EOF
desktop-file-validate "$desktop"
mkdir dist/debian-meta
mkdir dist/debian-meta/debian
printf 'Source: terust\nSection: net\n\nPackage: terust\nArchitecture: amd64\n' > dist/debian-meta/debian/control
depends=$(cd dist/debian-meta && dpkg-shlibdeps -O ../debian/usr/lib/terust/bin/terust)
[[ "$depends" == shlibs:Depends=*libc6* ]]
cat > "$root/DEBIAN/control" <<EOF
Package: terust
Version: $deb_version
Architecture: amd64
Maintainer: Terust contributors <biaogd@users.noreply.github.com>
Section: net
Priority: optional
Homepage: https://github.com/biaogd/terust
Depends: ${depends#shlibs:Depends=}, libvulkan1, libxkbcommon-x11-0, libx11-xcb1, libwayland-client0, fonts-dejavu-core, xdg-utils
Recommends: mesa-vulkan-drivers, gnome-keyring, fonts-noto-cjk
Description: Terust SSH client with local terminals, SFTP and port forwarding
EOF
dpkg-deb --root-owner-group --build "$root" "$deb"
[[ $(dpkg-deb -f "$deb" Version) == "$deb_version" ]]
[[ $(dpkg-deb -f "$deb" Architecture) == amd64 ]]
dpkg-deb --extract "$deb" dist/extracted
diff -r "$root/usr" dist/extracted/usr
bash scripts/archive-linux.sh "$version"

# Install only on disposable hosted runners. Local packaging never invokes sudo.
if [[ ${GITHUB_ACTIONS:-} == true && ${RUNNER_ENVIRONMENT:-} == github-hosted ]]; then
    if dpkg-query -W terust 2>/dev/null; then exit 1; fi
    scratch=$(mktemp -d)
    trap 'rm -rf -- "$scratch"' EXIT
    # The headless launch check requires a vault that does not exist yet.
    data="$scratch/Terust 测试"
    sudo apt-get install -y --no-install-recommends "./$deb"
    cmp /usr/bin/terust "$app/bin/terust"
    cmp /usr/lib/terust/Resources/THIRD-PARTY-NOTICES.txt dist/prepared/THIRD-PARTY-NOTICES.txt
    bash scripts/test-linux.sh --installed "$data"
    db="$data/vault.sqlite3"
    before=$(sha256sum "$db")
    sudo dpkg -i "$deb"
    [[ $(sha256sum "$db") == "$before" ]]
    xvfb-run -a -s '-screen 0 1440x960x24' dbus-run-session -- bash -euc '
        openbox --sm-disable &
        wm=$!
        TERUST_DATA_DIR="$1" /usr/bin/terust &
        pid=$!
        timeout 30s xdotool search --sync --onlyvisible --name "^Terust - Hosts$"
        kill "$pid" "$wm"
        wait "$pid" || test "$?" -eq 143
    ' _ "$data"
    before=$(sha256sum "$db")
    sudo dpkg --purge terust
    [[ ! -e /usr/bin/terust && ! -L /usr/bin/terust && ! -e /usr/share/applications/dev.terust.desktop.desktop ]]
    [[ $(sha256sum "$db") == "$before" ]]
    echo "DEB installed, reinstalled, reopened and purged with the vault intact"
fi
node scripts/release-assets.mjs seal "$tag"
