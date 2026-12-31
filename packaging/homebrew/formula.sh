#!/usr/bin/env bash
# Prints the formula for Homebrew: formula.sh VERSION SHA256_ARM SHA256_INTEL
set -euo pipefail
version=$1 arm=$2 intel=$3
for sum in "$arm" "$intel"; do
    if [[ ! $sum =~ ^[0-9a-f]{64}$ ]]; then echo "not a checksum: $sum" >&2; exit 1; fi
done
from=https://github.com/gbomacfly/groovelint/releases/download/v$version/groovelint-v$version
cat <<FORMULA
# Written by the CI of https://github.com/gbomacfly/groovelint, changes here are lost.
class Groovelint < Formula
  desc "Checks, tags, sorts and looks after your music library"
  homepage "https://gbomacfly.github.io/groovelint/"
  version "$version"
  license "Apache-2.0"
  depends_on :macos

  on_arm do
    url "$from-aarch64-apple-darwin.tar.gz"
    sha256 "$arm"
  end
  on_intel do
    url "$from-x86_64-apple-darwin.tar.gz"
    sha256 "$intel"
  end

  def install
    bin.install "groovelint"
    man1.install "groovelint.1"
    (man/"de/man1").install "groovelint.de.1" => "groovelint.1"
  end

  def caveats
    <<~TEXT
      Start it with your music folder, then open http://127.0.0.1:3230
        groovelint serve ~/Music
    TEXT
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/groovelint --version")
  end
end
FORMULA
