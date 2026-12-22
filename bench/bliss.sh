#!/usr/bin/env bash
# Runs the official bliss image on a synthetic library and logs CPU and memory,
# as a baseline for groovelint. Only ever uses the generated library.
#
# usage: bench/bliss.sh [tracks]      (default 10000)
#
# bliss has no documented "scan finished" signal, so: open the UI, set the music
# folder to /music and note the time when all albums are assessed. The CSV shows
# the same moment as the point where the CPU load drops for good.
set -euo pipefail
cd "$(dirname "$0")/.."
tracks=${1:-10000}
work=bench/work/bliss-$tracks
image=elstensoftware/bliss:latest
name=groovelint-bench-bliss

cargo build --release -p groovelint-testlib
if [[ ! -f $work/music/manifest.json ]]; then
    rm -rf "$work"
    target/release/groovelint-testlib generate "$work/music" --tracks "$tracks"
fi
# always start with an empty bliss database
rm -rf "$work/config"
mkdir -p "$work/config"

cleanup() { docker rm -f "$name" >/dev/null 2>&1 || true; }
trap cleanup EXIT INT TERM
cleanup
docker run -d --name "$name" --user "$(id -u):$(id -g)" \
    -p 127.0.0.1:3220:3220 -p 127.0.0.1:3221:3221 \
    -v "$PWD/$work/config:/config" -v "$PWD/$work/music:/music" "$image" >/dev/null
docker image inspect "$image" --format 'image {{index .RepoDigests 0}}, {{.Size}} bytes'

csv=$work/stats.csv
echo "seconds,cpu,memory" >"$csv"
echo "UI: http://localhost:3220   log: $csv   stop: Ctrl-C"
start=$SECONDS
while stats=$(docker stats --no-stream --format '{{.CPUPerc}},{{.MemUsage}}' "$name"); do
    echo "$((SECONDS - start)),${stats%% / *}" | tee -a "$csv"
    sleep 5
done
