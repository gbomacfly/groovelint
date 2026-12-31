#!/usr/bin/env bash
# Creates a Debian container with groovelint on a Proxmox VE host. Run this in the shell of the host:
#
#   bash -c "$(wget -qO- https://raw.githubusercontent.com/gbomacfly/groovelint/main/packaging/proxmox/create.sh)"
#
# With YES=1 it asks nothing. These variables replace the defaults:
#   MUSIC        folder with the music on the host, such as /tank/music
#   WRITE        1 = groovelint may change the files. Otherwise it can only read them
#   CTID CT_HOSTNAME STORAGE TEMPLATE_STORAGE BRIDGE VLAN IP GATEWAY DISK MEMORY CORES
set -Eeuo pipefail

readonly APT=${APT:-https://gbomacfly.github.io/apt}
readonly TITLE=groovelint
# where Proxmox VE keeps things. Only the test changes these, and APT
readonly CONF=${CONF:-/etc/pve/lxc} SUB=${SUB:-/etc}

created=
info() { printf '\033[36m==>\033[0m %s\n' "$*"; }
die() {
    printf '\033[31mError:\033[0m %s\n' "$*" >&2
    exit 1
}
failed() {
    printf '\033[31mError:\033[0m the script stopped in line %s, see the message above.\n' "$1" >&2
    if [[ -n $created ]]; then
        echo "Container $CTID is still there, so that you can take a look. To delete it:" >&2
        echo "  pct stop $CTID; pct destroy $CTID" >&2
    fi
}
trap 'failed $LINENO' ERR

if [[ $(id -u) != 0 ]]; then die "please run this as root."; fi
if ! command -v pct >/dev/null || ! command -v pveam >/dev/null; then
    die "this is no Proxmox VE host. Run this in the shell of the host, not in a container."
fi
if [[ $(dpkg --print-architecture) != amd64 ]]; then die "only hosts with amd64 are supported."; fi

# Questions

interactive() { [[ -z ${YES:-} ]]; }
storages() { pvesm status --content "$1" | awk 'NR > 1 && $3 == "active" { print $1 }'; }
bridges() { find /sys/class/net -maxdepth 1 -name 'vmbr*' -printf '%f\n' | sort -V; }
ask() { whiptail --title "$TITLE" --inputbox "$1" 11 70 "$2" 3>&1 1>&2 2>&3; }
cancelled() {
    echo "Cancelled, nothing has changed."
    exit 0
}
# only asks if there is a choice
choose() {
    local question=$1 items=() option
    shift
    if [[ $# -le 1 ]] || ! interactive; then
        echo "${1:-}"
        return
    fi
    for option in "$@"; do items+=("$option" ""); done
    whiptail --title "$TITLE" --menu "$question" 16 70 8 "${items[@]}" 3>&1 1>&2 2>&3
}

CTID=${CTID:-$(pvesh get /cluster/nextid | tr -d '"')}
CT_HOSTNAME=${CT_HOSTNAME:-groovelint}
MUSIC=${MUSIC:-}
WRITE=${WRITE:-}
VLAN=${VLAN:-}
IP=${IP:-dhcp}
GATEWAY=${GATEWAY:-}
DISK=${DISK:-8}
MEMORY=${MEMORY:-1024}
CORES=${CORES:-2}

mode=default
if interactive; then
    mode=$(whiptail --title "$TITLE" --menu \
        "This creates a container with groovelint.\n\nDefaults: ID $CTID, $CORES cores, $MEMORY MB memory, $DISK GB disk, address by DHCP" \
        16 74 2 default "Use the defaults" advanced "Change them" 3>&1 1>&2 2>&3) || cancelled
    MUSIC=$(ask "Folder with your music on this host, such as /tank/music:" "$MUSIC") || cancelled
fi
if [[ -z $MUSIC ]]; then die "groovelint needs a folder with music. Without questions: MUSIC=/tank/music"; fi
if [[ $MUSIC != /* || ! -d $MUSIC ]]; then die "there is no folder \"$MUSIC\" on this host."; fi
MUSIC=$(realpath "$MUSIC")
if [[ $MUSIC == / ]]; then die "the music needs a folder of its own."; fi
if [[ $MUSIC == *[,$'\n']* ]]; then die "Proxmox VE does not allow a comma in \"$MUSIC\"."; fi
owner=$(stat -c %u "$MUSIC")
group=$(stat -c %g "$MUSIC")
if interactive && [[ -z $WRITE && $owner != 0 ]]; then
    if whiptail --title "$TITLE" --defaultno --yesno \
        "May groovelint change files in $MUSIC?\n\nNo: it can only read them.\nYes: you still have to allow it in its settings, and see a preview first. Have a backup." \
        13 74; then
        WRITE=1
    else
        # Esc is no answer
        if [[ $? != 1 ]]; then cancelled; fi
    fi
fi

if [[ -z ${STORAGE:-} ]]; then
    mapfile -t found < <(storages rootdir)
    STORAGE=$(choose "Storage for the container:" "${found[@]}") || cancelled
fi
if [[ -z $STORAGE ]]; then die "no active storage takes containers. Allow \"Container\" for one under Datacenter > Storage."; fi
if [[ -z ${TEMPLATE_STORAGE:-} ]]; then
    mapfile -t found < <(storages vztmpl)
    TEMPLATE_STORAGE=${found[0]:-}
fi
if [[ -z $TEMPLATE_STORAGE ]]; then
    die "no active storage takes templates. Allow \"Container template\" for one under Datacenter > Storage."
fi
if [[ -z ${BRIDGE:-} ]]; then
    mapfile -t found < <(bridges)
    BRIDGE=$(choose "Network (bridge):" "${found[@]}") || cancelled
fi
if [[ -z $BRIDGE ]]; then die "there is no bridge for the network, such as vmbr0."; fi

if [[ $mode == advanced ]]; then
    CTID=$(ask "ID of the container:" "$CTID") || cancelled
    CT_HOSTNAME=$(ask "Host name:" "$CT_HOSTNAME") || cancelled
    CORES=$(ask "CPU cores:" "$CORES") || cancelled
    MEMORY=$(ask "Memory in MB:" "$MEMORY") || cancelled
    DISK=$(ask "Disk in GB:" "$DISK") || cancelled
    VLAN=$(ask "VLAN tag (empty for none):" "$VLAN") || cancelled
    IP=$(ask "IPv4 address, \"dhcp\" or such as 192.168.1.50/24:" "$IP") || cancelled
    if [[ $IP != dhcp ]]; then GATEWAY=$(ask "Gateway, such as 192.168.1.1:" "$GATEWAY") || cancelled; fi
fi
for value in "$CTID" "$CORES" "$MEMORY" "$DISK"; do
    if [[ ! $value =~ ^[1-9][0-9]*$ ]]; then die "\"$value\" is not a number."; fi
done
if [[ ! $CT_HOSTNAME =~ ^[A-Za-z0-9]([A-Za-z0-9.-]*[A-Za-z0-9])?$ ]]; then die "\"$CT_HOSTNAME\" is no host name."; fi
if [[ -n $VLAN && ! $VLAN =~ ^[1-9][0-9]*$ ]]; then die "\"$VLAN\" is no VLAN tag."; fi
if [[ $IP != dhcp ]]; then
    if [[ ! $IP =~ ^[0-9]+(\.[0-9]+){3}/[0-9]+$ ]]; then die "\"$IP\" needs the form 192.168.1.50/24."; fi
    if [[ ! $GATEWAY =~ ^[0-9]+(\.[0-9]+){3}$ ]]; then die "\"$GATEWAY\" is no gateway."; fi
fi
if pct status "$CTID" >/dev/null 2>&1 || qm status "$CTID" >/dev/null 2>&1; then die "the ID $CTID is taken."; fi

# Whose files are these? In an unprivileged container, user 1000 is user 101000 on the host, who
# may not even read them. So the user of groovelint becomes the owner of the music folder:
# - 100000 to 165535: a user of other containers, who has the same number in this one
# - others: a mapping for this single number
# - root: never. Reading works if everybody may read the folder
id_inside() {
    if (($1 > 100000 && $1 < 165536)); then echo $(($1 - 100000)); else echo 1000; fi
}
needs_mapping() { (($1 != 0 && ($1 < 100000 || $1 > 165535))); }
mapping() {
    if needs_mapping "$2"; then
        echo "lxc.idmap: $1 0 100000 1000"
        echo "lxc.idmap: $1 1000 $2 1"
        echo "lxc.idmap: $1 1001 101001 64535"
    else
        echo "lxc.idmap: $1 0 100000 65536"
    fi
}
if [[ $WRITE == 1 ]] && { ((owner == 0 || owner == 100000)); }; then
    die "$MUSIC belongs to root. For changes, it has to belong to a normal user, for example after: chown -R 1000:1000 \"$MUSIC\""
fi
uid=$(id_inside "$owner")
gid=$(id_inside "$group")

# The container

# Debian 13 needs Proxmox VE 9
debian=12
pve=$(pveversion | sed -n 's|^pve-manager/\([0-9]*\).*|\1|p')
if ((${pve:-0} >= 9)); then debian=13; fi

info "Downloading Debian $debian"
pveam update >/dev/null || true # the list from last time may do
template=$(pveam available --section system | awk '{ print $2 }' | grep "^debian-$debian-standard_.*amd64" | sort -V | tail -n 1) || true
if [[ -z $template ]]; then die "there is no template of Debian $debian."; fi
pveam download "$TEMPLATE_STORAGE" "$template" >/dev/null

net="name=eth0,bridge=$BRIDGE,ip=$IP"
if [[ -n $GATEWAY ]]; then net+=",gw=$GATEWAY"; fi
if [[ -n $VLAN ]]; then net+=",tag=$VLAN"; fi
mount="$MUSIC,mp=/music"
if [[ $WRITE != 1 ]]; then mount+=",ro=1"; fi

info "Creating container $CTID ($CT_HOSTNAME) on $STORAGE"
pct create "$CTID" "$TEMPLATE_STORAGE:vztmpl/$template" \
    --hostname "$CT_HOSTNAME" --ostype debian --unprivileged 1 --features nesting=1 \
    --cores "$CORES" --memory "$MEMORY" --swap 512 --rootfs "$STORAGE:$DISK" \
    --net0 "$net" --mp0 "$mount" --onboot 1 \
    --description "groovelint, looks after your music. https://github.com/gbomacfly/groovelint" >/dev/null
created=1

if needs_mapping "$owner" || needs_mapping "$group"; then
    # root of the host has to be allowed to hand out these numbers
    allow() {
        if needs_mapping "$2" && ! grep -qx "root:$2:1" "$1"; then echo "root:$2:1" >>"$1"; fi
    }
    allow "$SUB/subuid" "$owner"
    allow "$SUB/subgid" "$group"
    { mapping u "$owner" && mapping g "$group"; } >>"$CONF/$CTID.conf"
fi
pct start "$CTID"

inside() { pct exec "$CTID" -- env LC_ALL=C.UTF-8 DEBIAN_FRONTEND=noninteractive bash -c "$1"; }

info "Waiting for the network"
online=
for _ in {1..30}; do
    if inside "getent hosts deb.debian.org" >/dev/null 2>&1; then
        online=1
        break
    fi
    sleep 2
done
if [[ -z $online ]]; then
    echo "To delete the container: pct stop $CTID; pct destroy $CTID" >&2
    die "container $CTID cannot reach the internet. Check the bridge, the VLAN and the address."
fi

info "Installing groovelint, this takes a few minutes"
# The package takes the user if there is one already
inside "set -e
    getent group $gid >/dev/null || groupadd --gid $gid groovelint
    useradd --uid $uid --gid $gid --home-dir /var/lib/groovelint --no-create-home --shell /usr/sbin/nologin groovelint
    apt-get update -q
    apt-get upgrade -yq
    apt-get install -yq --no-install-recommends ca-certificates curl
    install -d -m 755 /etc/apt/keyrings
    curl -fsSLo /etc/apt/keyrings/gbomacfly.asc $APT/gbomacfly.asc
    curl -fsSLo /etc/apt/sources.list.d/gbomacfly.sources $APT/gbomacfly.sources
    apt-get update -q
    apt-get install -yq groovelint
    sed -i -e 's|^GROOVELINT_MUSIC=.*|GROOVELINT_MUSIC=/music|' \
        -e 's|^GROOVELINT_LISTEN=.*|GROOVELINT_LISTEN=0.0.0.0:3230|' /etc/default/groovelint
    systemctl enable -q --now groovelint" >/dev/null

inside "for i in {1..30}; do
        if curl -fsSo /dev/null http://127.0.0.1:3230/health 2>/dev/null; then exit 0; fi
        sleep 1
    done
    exit 1" || die "groovelint does not answer. Its log: pct exec $CTID -- journalctl -u groovelint -n 30"

may() { inside "setpriv --reuid $uid --regid $gid --clear-groups test $1 /music"; }
address=$(inside "hostname -I" | awk '{ print $1 }')
echo
info "Done: http://$address:3230"
if ! may -r || ! may -x; then
    echo "    But groovelint may not read $MUSIC. On this host, let everybody read it, or give it to a normal user."
elif [[ $WRITE == 1 ]] && ! may -w; then
    echo "    But groovelint may not write to $MUSIC. Check the permissions of its owner."
fi
if [[ $WRITE == 1 ]]; then
    echo "    To let it change files, also tick the folder under Settings > Rules and files > Changing files."
fi
cat <<EOF

  Set a password first, under Settings > Login. Until then, everybody in your network can use it.

  Console:  pct enter $CTID
  Update:   pct exec $CTID -- bash -c "apt update && apt upgrade -y"
  Settings of the service: /etc/default/groovelint in the container

  Backups of the container do not contain the music.
EOF
