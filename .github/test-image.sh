#!/usr/bin/env bash
# Starts both images the way docker-compose.yaml does, waits until they are healthy and
# makes a backup. Then the one for Home Assistant, the way that does it.
set -euo pipefail
work=$(mktemp -d)
mkdir "$work/config" "$work/backup" "$work/music"
chmod 777 "$work/config" "$work/backup"
docker build -q -t groovelint-test .
docker build -q -t groovelint-test-rclone --target with-rclone .
sed -e "s|ghcr.io/gbomacfly/groovelint:latest|groovelint-test|" \
    -e "s|\./config|$work/config|" -e "s|\./backup|$work/backup|" -e "s|/path/to/music|$work/music|" \
    docker-compose.yaml >"$work/docker-compose.yaml"
compose() { docker compose -f "$work/docker-compose.yaml" "$@"; }
trap 'compose logs; compose down' EXIT

healthy() {
    for _ in $(seq 30); do
        if curl -fsS http://127.0.0.1:3230/health; then
            echo
            docker exec groovelint /groovelint health
            return
        fi
        sleep 1
    done
    echo "the container does not answer" >&2
    return 1
}

compose up -d
healthy
grep -q "Welcome to groovelint" <<<"$(curl -fsSL http://127.0.0.1:3230/)"
grep -q "No music found yet" <<<"$(curl -fsS "http://127.0.0.1:3230/?q=")"
docker exec groovelint /groovelint backup
backup=$(find "$work/backup" -name 'groovelint-*.tar.gz' | sort | tail -1)
test -n "$backup"
compose down
compose run --rm groovelint restore "/backup/$(basename "$backup")"

# the other image, with a target that rclone writes to
printf '[there]\ntype = local\n' >"$work/config/rclone.conf"
printf '[backup]\nremotes = ["there:/backup/remote"]\n' >"$work/config/groovelint.toml"
chmod -R a+rwX "$work/config" 2>/dev/null || sudo chmod -R a+rwX "$work/config"
sed -i "s|image: groovelint-test$|image: groovelint-test-rclone|" "$work/docker-compose.yaml"
compose up -d
healthy
docker exec groovelint rclone version
docker exec groovelint /groovelint backup
ls "$work"/backup/remote/groovelint-*.tar.gz
compose down

# the app of Home Assistant: as root, with its own options
docker build -q -t groovelint-test-ha --target home-assistant --build-arg VERSION=1.2.3 .
test "$(docker inspect -f '{{index .Config.Labels "io.hass.version"}}' groovelint-test-ha)" = 1.2.3
mkdir "$work/data"
echo '{"folders": ["/media/music"]}' >"$work/data/options.json"
docker run -d --name groovelint --init -p 127.0.0.1:3230:3230 \
    -v "$work/data:/data" -v "$work/music:/media/music" groovelint-test-ha
trap 'docker logs groovelint; docker rm -f groovelint' EXIT
healthy
test -f "$work/data/groovelint.db"
grep -q "Welcome to groovelint" <<<"$(curl -fsSL http://127.0.0.1:3230/)"
docker image ls --filter reference='groovelint-test*'
