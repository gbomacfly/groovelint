#!/usr/bin/env bash
# Prints a man page with version and date: fill.sh groovelint.1|groovelint.de.1 VERSION
set -euo pipefail
page=$1 version=$2
here=$(cd "$(dirname "$0")" && pwd)
# the day of this version in the changelog
date=$(awk -v v="## [$version] - " 'index($0, v) == 1 { print substr($0, length(v) + 1); exit }' "$here/../../CHANGELOG.md")
if [[ ! $date =~ ^[0-9]{4}-[0-9]{2}-[0-9]{2}$ ]]; then echo "no date for version $version in CHANGELOG.md" >&2; exit 1; fi
sed "1d; s/@VERSION@/$version/; s/@DATE@/$date/" "$here/$page"
