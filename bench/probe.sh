#!/usr/bin/env bash
# Raw tag reading speed on a synthetic library. Upper limit for the scanner.
# usage: bench/probe.sh [tracks]      (default 50000, needs about 2 GB)
set -euo pipefail
cd "$(dirname "$0")/.."
tracks=${1:-50000}
lib=bench/work/lib-$tracks
cargo build --release -p groovelint-testlib
bin=target/release/groovelint-testlib
if [[ ! -f $lib/manifest.json ]]; then
    rm -rf "$lib"   # left over from an aborted run
    "$bin" generate "$lib" --tracks "$tracks"
fi
for run in 1 2 3; do
    echo "run $run"
    "$bin" probe "$lib"
done
