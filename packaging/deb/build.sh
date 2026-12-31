#!/usr/bin/env bash
# Packs a finished program: build.sh PROGRAM VERSION amd64|arm64
# The result is groovelint_VERSION_ARCH.deb in the current folder.
set -euo pipefail
program=$1 version=$2 arch=$3
here=$(cd "$(dirname "$0")" && pwd)
root=$(mktemp -d)
chmod 755 "$root"
doc=$root/usr/share/doc/groovelint
install -D -m 755 "$program" "$root/usr/bin/groovelint"
install -D -m 644 "$here/groovelint.service" "$root/usr/lib/systemd/system/groovelint.service"
install -D -m 644 "$here/default" "$root/etc/default/groovelint"
install -D -m 644 "$here/../../README.md" "$doc/README.md"
{
    echo "groovelint, https://github.com/gbomacfly/groovelint"
    echo "License: Apache-2.0, see /usr/share/common-licenses/Apache-2.0"
} >"$doc/copyright"
chmod 644 "$doc/copyright"
gzip -9n <"$here/../../CHANGELOG.md" >"$doc/changelog.gz"
man=$root/usr/share/man
install -d -m 755 "$man/man1" "$man/de/man1"
"$here/../man/fill.sh" groovelint.1 "$version" | gzip -9n >"$man/man1/groovelint.1.gz"
"$here/../man/fill.sh" groovelint.de.1 "$version" | gzip -9n >"$man/de/man1/groovelint.1.gz"
chmod 644 "$man/man1/groovelint.1.gz" "$man/de/man1/groovelint.1.gz"
mkdir "$root/DEBIAN"
install -m 755 "$here/postinst" "$here/prerm" "$here/postrm" "$root/DEBIAN"
echo /etc/default/groovelint >"$root/DEBIAN/conffiles"
size=$(du -sk --exclude=DEBIAN "$root" | cut -f1)
cat >"$root/DEBIAN/control" <<CONTROL
Package: groovelint
Version: $version
Architecture: $arch
Maintainer: gbomacfly <gbomacfly@users.noreply.github.com>
Installed-Size: $size
Depends: passwd
Suggests: rclone
Section: sound
Priority: optional
Homepage: https://gbomacfly.github.io/groovelint/
Description: checks, tags, sorts and looks after your music library
 A web UI that finds problems in a music collection and repairs them, always
 with a preview and undo: tags, covers, genres, file names, folders and
 duplicates. Matches albums with MusicBrainz, detects BPM and key.
CONTROL
dpkg-deb --root-owner-group -Zxz --build "$root" "groovelint_${version}_$arch.deb"
