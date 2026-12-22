#!/usr/bin/env bash
# First scan, rescan and check on a synthetic library.
# usage: bench/scan.sh [tracks]      (default 50000, needs about 2 GB)
set -euo pipefail
cd "$(dirname "$0")/.."
tracks=${1:-50000}
lib=bench/work/lib-$tracks
db=bench/work/scan.db
cargo build --release -p groovelint-testlib -p groovelint
if [[ ! -f $lib/manifest.json ]]; then
    rm -rf "$lib"   # left over from an aborted run
    target/release/groovelint-testlib generate "$lib" --tracks "$tracks"
fi
rm -f "$db"*
export TIMEFORMAT='   %R s wall, %U s user, %S s system'
measure() {
    echo "== $1"
    shift
    local code=0
    time target/release/groovelint --db "$db" "$@" >/dev/null || code=$?
    # 1 only means that problems were found
    if ((code > 1)); then exit "$code"; fi
}
measure "first scan" scan "$lib"
measure "rescan, nothing changed" scan
measure "check without scan" check --no-scan
ls -l "$db"
# peak memory of a first scan, if GNU time is there
if command -v /usr/bin/time >/dev/null && /usr/bin/time -f '' true 2>/dev/null; then
    /usr/bin/time -f 'peak memory first scan: %M KB' \
        target/release/groovelint --db "$db.2" scan "$lib" >/dev/null
fi
