#!/usr/bin/env bash
# Installs a package, runs it as a service and removes it again: test.sh FILE.deb
# Changes this computer, so only for the CI or a virtual machine.
set -euo pipefail
file=$(realpath "$1")
# not below /tmp, the service has one of its own
music="/srv/groovelint-test/my music"
sudo mkdir -p "$music"
answers() {
    for _ in $(seq 30); do
        if curl -fsS http://127.0.0.1:3230/health; then echo; return; fi
        sleep 1
    done
    sudo journalctl -u groovelint --no-pager | tail -n 50
    echo "the service does not answer" >&2
    return 1
}
sudo apt-get install -y -q "$file"
# not with "man groovelint": images for the CI and containers often leave out the man pages
version=$(dpkg-deb -f "$file" Version)
for page in man1 de/man1; do
    text=$(dpkg-deb --fsys-tarfile "$file" | tar -xO "./usr/share/man/$page/groovelint.1.gz" | gunzip)
    grep -qF "\"groovelint $version\"" <<<"$text"
done
systemd-analyze verify /usr/lib/systemd/system/groovelint.service
if systemctl is-active -q groovelint; then echo "it must not start by itself" >&2; exit 1; fi
sudo sed -i "s|^GROOVELINT_MUSIC=.*|GROOVELINT_MUSIC=\"'$music'\"|" /etc/default/groovelint
sudo systemctl enable --now groovelint
answers
sudo journalctl -u groovelint --no-pager | grep -F "$music"
[[ $(ps -o user= -C groovelint | tr -d ' ') == groovelint ]]
# an update keeps the settings and starts the new version
before=$(systemctl show -p MainPID --value groovelint)
sudo apt-get install -y -q --reinstall "$file"
grep -qF "$music" /etc/default/groovelint
answers
[[ $(systemctl show -p MainPID --value groovelint) != "$before" ]]
sudo apt-get purge -y -q groovelint
if systemctl is-active -q groovelint; then echo "it still runs" >&2; exit 1; fi
sudo test -f /var/lib/groovelint/groovelint.db   # undo is not lost
