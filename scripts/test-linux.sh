#!/usr/bin/env bash
# Run from the repository root after cargo build --locked -p terust.
set -euo pipefail
[[ $(uname -s) == Linux ]]
root=$(mktemp -d)
trap 'rm -rf -- "$root"' EXIT
unset WAYLAND_DISPLAY ZED_HEADLESS GNOME_KEYRING_CONTROL DBUS_SESSION_BUS_ADDRESS TERUST_INSTALLED_SMOKE
export XDG_RUNTIME_DIR="$root/runtime" XDG_DATA_HOME="$root/data" XDG_CONFIG_HOME="$root/config"
export TERUST_DATA_DIR="$root/vault"
mkdir -m 700 "$XDG_RUNTIME_DIR" "$XDG_DATA_HOME" "$XDG_CONFIG_HOME"
export TERUST_TEST_BINARY="${CARGO_TARGET_DIR:-target}/debug/terust"
if [[ ${1:-} == --installed ]]; then
    export TERUST_TEST_BINARY=/usr/bin/terust
    export TERUST_DATA_DIR="${2:?Missing isolated data directory}"
    export TERUST_INSTALLED_SMOKE=1
elif [[ ${1:-} == --archive ]]; then
    export TERUST_TEST_BINARY="${2:?Missing extracted executable}"
    export TERUST_INSTALLED_SMOKE=1
fi
test -x "$TERUST_TEST_BINARY"
if result=$(env -u DISPLAY "$TERUST_TEST_BINARY" 2>&1); then exit 1; fi
[[ "$result" == *"Wayland or X11"* ]] || { echo 'Missing headless error' >&2; exit 1; }
[[ ! -e "$TERUST_DATA_DIR" ]] || { echo 'Expected no vault after headless launch' >&2; exit 1; }
if result=$(env -u DISPLAY "$TERUST_TEST_BINARY" hosts list 2>&1); then exit 1; fi
[[ "$result" == *"Configure MCP"* ]]

xvfb-run -a -s '-screen 0 1440x960x24 -nolisten tcp' dbus-run-session -- bash -euo pipefail <<'SESSION'
openssl rand -hex 32 | gnome-keyring-daemon --unlock --components=secrets
# A bare Xvfb has no window manager to deliver initial focus and expose events.
openbox --sm-disable &
wm=$!
trap 'kill "$wm" 2>/dev/null || true' EXIT
timeout 15s bash -c 'until xprop -root _NET_SUPPORTING_WM_CHECK | grep -q "window id"; do sleep 0.1; done'
"$TERUST_TEST_BINARY" &
pid=$!
trap 'kill "$pid" "$wm" 2>/dev/null || true' EXIT
window=$(timeout 30s xdotool search --sync --onlyvisible --limit 1 --name '^Terust - Hosts$')
[[ $(xdotool search --onlyvisible --limit 1 --class '^dev\.terust\.desktop$') == "$window" ]]
for _ in {1..60}; do
    kill -0 "$pid"
    sleep 0.2
    colors=$(import -window "$window" -format '%k' info:)
    if (( colors > 16 )); then break; fi
done
if (( colors <= 16 )); then
    echo "The Terust window stayed blank in Xvfb" >&2
    exit 1
fi
echo "Terust rendered in Xvfb ($colors colors)"
test -s "$TERUST_DATA_DIR/vault.sqlite3"
wait_title() {
    for _ in {1..100}; do
        if [[ $(xdotool getwindowname "$window") == "Terust - $1" ]]; then return; fi
        sleep 0.1
    done
    echo "Expected $1, found $(xdotool getwindowname "$window")" >&2
    return 1
}
xdotool windowactivate --sync "$window" key --delay 65 ctrl+shift+t
wait_title 'New Tab'
xdotool key --delay 65 ctrl+shift+w
wait_title Hosts
xdotool key --delay 65 ctrl+shift+l
wait_title 'Local Terminal'
xdotool key --delay 65 ctrl+shift+w
wait_title Hosts
xdotool key --delay 65 ctrl+comma
settings=$(timeout 15s xdotool search --sync --onlyvisible --limit 1 --name '^Terust - Settings$')
xdotool windowactivate --sync "$settings" key --delay 65 ctrl+w
timeout 10s bash -c 'while xdotool search --onlyvisible --name "^Terust - Settings$"; do sleep 0.1; done'
wait_title Hosts
xdotool windowactivate --sync "$window" key --delay 65 ctrl+shift+n
timeout 15s bash -c 'until [[ $(xdotool search --onlyvisible --name "^Terust - Hosts$" | wc -l) == 2 ]]; do sleep 0.1; done'
echo "X11 opened a second window and opened and closed New Tab, Local Terminal and Settings"
kill "$pid"
wait "$pid" || test "$?" -eq 143
kill "$wm"
wait "$wm" || test "$?" -eq 143
trap - EXIT
if [[ ${TERUST_INSTALLED_SMOKE:-} == 1 ]]; then exit 0; fi
unset TERUST_DATA_DIR

bash scripts/test-workspace.sh --workspace
cargo test --workspace --locked --lib -- --ignored --exact logs::tests::encrypted_logs_reopen_with_the_same_device_key
cargo test --workspace --locked --test macos_sessions --test mcp -- --ignored --test-threads=1
TERUST_TEST_DISK_SYNC=1 node sync-server/cloudflare/test.mjs
SESSION
