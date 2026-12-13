#!/bin/bash
# Only used by the protected macos-signing job on a fresh hosted runner.
set -euo pipefail
[[ "${GITHUB_ACTIONS:-}" == true && "${GITHUB_EVENT_NAME:-}" == push && "${GITHUB_REF:-}" == refs/tags/v* ]]
: "${DEVELOPER_ID_P12:?}" "${DEVELOPER_ID_PASSWORD:?}" "${NOTARY_KEY_P8:?}" "${NOTARY_KEY_ID:?}" "${NOTARY_ISSUER:?}"
umask 077
secrets=$(mktemp -d "$RUNNER_TEMP/terust-signing.XXXXXXXX")
export TERUST_KEYCHAIN="$secrets/release.keychain-db"
export TERUST_NOTARY_PROFILE=terust-release
cleanup() {
    if [[ -e "$TERUST_KEYCHAIN" ]]; then security delete-keychain "$TERUST_KEYCHAIN"; fi
    rm -rf "$secrets"
}
trap cleanup EXIT
password=$(openssl rand -hex 32)
security create-keychain -p "$password" "$TERUST_KEYCHAIN"
security set-keychain-settings -lut 7200 "$TERUST_KEYCHAIN"
security unlock-keychain -p "$password" "$TERUST_KEYCHAIN"
printf '%s' "$DEVELOPER_ID_P12" | base64 -D -o "$secrets/developer.p12"
printf '%s' "$NOTARY_KEY_P8" | base64 -D -o "$secrets/api.p8"
security import "$secrets/developer.p12" -k "$TERUST_KEYCHAIN" -P "$DEVELOPER_ID_PASSWORD" -T /usr/bin/codesign
security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$password" "$TERUST_KEYCHAIN"
identity=$(security find-identity -v -p codesigning "$TERUST_KEYCHAIN" | awk '/Developer ID Application:/{print $2}')
[[ "$identity" =~ ^[[:xdigit:]]{40}$ ]] || { echo "Expected one Developer ID Application identity" >&2; exit 1; }
export TERUST_SIGN_IDENTITY="$identity"
xcrun notarytool store-credentials "$TERUST_NOTARY_PROFILE" --keychain "$TERUST_KEYCHAIN" \
    --key "$secrets/api.p8" --key-id "$NOTARY_KEY_ID" --issuer "$NOTARY_ISSUER"
unset DEVELOPER_ID_P12 DEVELOPER_ID_PASSWORD NOTARY_KEY_P8 NOTARY_KEY_ID NOTARY_ISSUER password
node scripts/release.mjs --tagged --notarize --tag "$GITHUB_REF_NAME" --build "$GITHUB_RUN_NUMBER"
