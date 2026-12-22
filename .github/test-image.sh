#!/usr/bin/env bash
# Starts the image the way compose.yaml does and waits until it is healthy.
set -euo pipefail
work=$(mktemp -d)
mkdir "$work/config" "$work/music"
chmod 777 "$work/config"
docker build -q -t groovelint-test .
sed -e "s|ghcr.io/gbomacfly/groovelint:latest|groovelint-test|" \
    -e "s|\./config|$work/config|" -e "s|/path/to/music|$work/music|" \
    compose.yaml >"$work/compose.yaml"
compose() { docker compose -f "$work/compose.yaml" "$@"; }
trap 'compose logs; compose down' EXIT
compose up -d
for _ in $(seq 30); do
    if curl -fsS http://127.0.0.1:3230/health; then
        echo
        docker exec groovelint /groovelint health
        grep -q "No music found yet" <<<"$(curl -fsS http://127.0.0.1:3230/)"
        docker image ls groovelint-test
        exit 0
    fi
    sleep 1
done
echo "the container does not answer" >&2
exit 1
