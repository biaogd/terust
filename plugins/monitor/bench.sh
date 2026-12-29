#!/bin/sh
# Replay synthetic Linux samples in the release host.
set -eu
cd "$(dirname "$0")/../.."
sh runtimes/quickjs/build.sh
bun packages/cli/index.ts build plugins/monitor
cargo build --locked --release --manifest-path plugins/monitor/bench/Cargo.toml --target-dir target
case "${1-}" in
    --plugins)
        bun packages/cli/index.ts build plugins/docker
        target/release/monitor-bench docker 90 100
        target/release/monitor-bench monitor 180 100 2 verify 2 churn ;;
    --verify)
        target/release/monitor-bench monitor 180 100 2 verify 2 churn
        target/release/monitor-bench monitor 180 1200 2 verify 64 churn bounded
        target/release/monitor-bench monitor 901 2 1 verify
        target/release/monitor-bench monitor 901 26 1 verify
        target/release/monitor-bench monitor 901 26 1 verify 1 churn bounded ;;
    "")
        for round in 1 2 3; do
            target/release/monitor-bench monitor 180 100 2
            target/release/monitor-bench monitor 30 1200 2
        done ;;
    *) echo "Usage: sh plugins/monitor/bench.sh [--verify|--plugins]" >&2; exit 2 ;;
esac
