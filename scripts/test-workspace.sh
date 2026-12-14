#!/usr/bin/env bash
# Pass --workspace or the portable package list used on Windows.
set -euo pipefail
tests=(cargo test --locked --no-fail-fast "$@")
# Keep loopback servers, real PTYs and system credential tests isolated.
result=0
"${tests[@]}" --lib --bins -- --test-threads=2 || result=1
"${tests[@]}" --test '*' -- --test-threads=1 || result=1
"${tests[@]}" --doc || result=1
exit "$result"
