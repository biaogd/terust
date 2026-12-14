#!/usr/bin/env bash
# Package the same staged application as the DEB, without system integration.
set -euo pipefail
export LC_ALL=C
version=${1:?Expected version}
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-(alpha|beta|rc)\.[0-9]+)?$ ]]
name="Terust-$version-Linux-amd64"
archive="dist/native/$name.tar.gz"
app=dist/debian/usr/lib/terust
[[ -x "$app/bin/terust" && -s "$app/Resources/THIRD-PARTY-NOTICES.txt" ]]
[[ ! -e "$archive" && ! -L "$archive" ]]
header=$(readelf -h "$app/bin/terust")
grep -Eq 'Class: +ELF64' <<< "$header"
grep -Eq 'Machine: +Advanced Micro Devices X86-64' <<< "$header"
tar --sort=name --owner=0 --group=0 --numeric-owner --transform="s,^terust,$name," \
    -czf "$archive" -C dist/debian/usr/lib terust

# Exercise the extracted tree outside the build directory, before installing the DEB.
scratch=$(mktemp -d)
trap 'rm -rf -- "$scratch"' EXIT
mkdir "$scratch/Linux test"
tar -xzf "$archive" -C "$scratch/Linux test"
unpacked="$scratch/Linux test/$name"
diff -r "$app" "$unpacked"
test -x "$unpacked/bin/terust"
if [[ ${GITHUB_ACTIONS:-} == true && ${RUNNER_ENVIRONMENT:-} == github-hosted ]]; then
    bash scripts/test-linux.sh --archive "$unpacked/bin/terust"
fi
