#!/usr/bin/env bash
# Runs create.sh with stand-ins for the commands of Proxmox VE: test.sh [IMAGE]
# The container is one of Docker without systemd, so only a real host shows whether the
# service starts there. The numbers of the users are checked with a real user namespace.
set -euo pipefail
if [[ $(id -u) != 0 ]]; then exec sudo --preserve-env=APT,DOCKER_ARGS "$0" "$@"; fi
here=$(cd "$(dirname "$0")" && pwd)
image=${1:-debian:13}
work=$(mktemp -d)
chmod 755 "$work"
name=groovelint-proxmox-test
trap 'docker rm -f "$name" >/dev/null 2>&1 || true; rm -rf "$work"' EXIT
mkdir "$work/bin" "$work/lxc" "$work/in"
export PATH=$work/bin:$PATH CONF=$work/lxc SUB=$work WORK=$work NAME=$name IMAGE=$image
fake() { cat >"$work/bin/$1" && chmod 755 "$work/bin/$1"; }
fake pvesh <<<$'#!/bin/bash\necho \'"100"\''
fake pveversion <<<$'#!/bin/bash\necho pve-manager/9.1.2/abc'
fake qm <<<$'#!/bin/bash\nexit 1'
fake dpkg <<<$'#!/bin/bash\necho amd64'
fake pvesm <<<$'#!/bin/bash\nprintf "Name Type Status\\nlocal dir active\\n"'
fake pveam <<<$'#!/bin/bash\nif [[ $1 == available ]]; then echo "system debian-13-standard_13.1-2_amd64.tar.zst"; fi'
fake pct <<'EOF'
#!/bin/bash
echo "$*" >>"$WORK/log"
case $1 in
status) exit 1 ;;
create)
    for a in "$@"; do if [[ ${last:-} == --mp0 ]]; then echo "$a" >"$WORK/mount"; fi; last=$a; done
    echo "arch: amd64" >"$CONF/$2.conf"
    ;;
start)
    IFS=, read -r from _ ro <"$WORK/mount"
    # shellcheck disable=SC2086 # several arguments
    docker run -d --init --name "$NAME" ${DOCKER_ARGS:-} -v "$from:/music${ro:+:ro}" \
        -v "$WORK/in/systemctl:/usr/local/bin/systemctl:ro" "$IMAGE" sleep infinity >/dev/null
    ;;
exec) shift 3; exec docker exec "$NAME" "$@" ;;
esac
EOF
cat >"$work/in/systemctl" <<'EOF'
#!/bin/bash
if [[ $1 != enable ]]; then exit 0; fi
set -a
. /etc/default/groovelint
HOME=/var/lib/groovelint GROOVELINT_DB=$HOME/groovelint.db
install -d -o groovelint "$HOME"
cd /
setsid setpriv --reuid groovelint --regid "$(id -g groovelint)" --clear-groups groovelint serve $GROOVELINT_MUSIC >/tmp/log 2>&1 &
EOF
chmod 755 "$work/in/systemctl"
music="$work/my music"
mkdir -m 750 "$music"
echo "root:100000:65536" | tee "$work/subuid" >"$work/subgid"
fails() {
    local text=$1
    shift
    if out=$(YES=1 BRIDGE=vmbr0 "$@" bash "$here/create.sh" 2>&1); then echo "this must not work: $*" >&2; exit 1; fi
    grep -qF "$text" <<<"$out" || { echo "$out"; exit 1; }
}
fails "needs a folder" env MUSIC=
fails "there is no folder" env MUSIC=/nowhere
fails "belongs to root" env MUSIC="$music" WRITE=1
if [[ -e $work/log ]] && grep -q '^create' "$work/log"; then echo "a container in spite of a mistake" >&2; exit 1; fi

# owner and group of the folder, whether it may be written, and the user in the container
try() {
    local owner=$1 group=$2 write=$3 inside=$4
    docker rm -f "$name" >/dev/null 2>&1 || true
    chown "$owner:$group" "$music"
    # the container of Docker has no numbers of its own: everybody has to get in there
    chmod 755 "$music"
    YES=1 BRIDGE=vmbr0 MUSIC=$music WRITE=$write bash "$here/create.sh" >"$work/out" || { cat "$work/out"; exit 1; }
    grep -q 'Done: http://' "$work/out"
    [[ $(docker exec "$name" sh -c 'echo $(id -u groovelint):$(id -g groovelint)') == "$inside" ]]
    docker exec "$name" ps -o args= -C groovelint 2>/dev/null || docker exec "$name" cat /tmp/log
    [[ $(<"$work/mount") == "$music,mp=/music$([[ $write == 1 ]] || echo ,ro=1)" ]]
    # the mapping as the kernel sees it: can this user read, and write?
    chmod 750 "$music"
    local conf=$work/lxc/100.conf k
    if ! grep -q idmap "$conf"; then
        printf 'lxc.idmap: %s 0 100000 65536\n' u g >>"$conf"
    fi
    # shellcheck disable=SC2016 # the inner shell fills this in
    unshare -U --keep-caps bash -c 'read -r; exec setpriv --reuid "$1" --regid "$2" --clear-groups test -r "$0" -a -w "$0"' \
        "$music" "${inside%:*}" "${inside#*:}" < <(sleep 1; echo) &
    local pid=$!
    sleep 0.4
    for k in u g; do
        sed -n "s/^lxc.idmap: $k //p" "$conf" | dd of="/proc/$pid/${k}id_map" bs=4096 status=none
    done
    wait "$pid"
    echo "owner $owner:$group, write=$write: good"
}
try 1000 100 1 1000:1000
grep -qx root:1000:1 "$work/subuid"
grep -qx root:100:1 "$work/subgid"
try 101005 101006 "" 1005:1006
if [[ $(grep -c . "$work/subuid") != 2 ]]; then echo "numbers allowed without need" >&2; exit 1; fi
echo "all good"
