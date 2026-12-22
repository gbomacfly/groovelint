#!/usr/bin/env bash
# Builds and packs the release files for all TARGETS (comma separated).
set -euo pipefail
version=$(cargo pkgid -p groovelint | sed 's/.*[#@]//')
if [[ ${GITHUB_REF_TYPE:-} == tag && $GITHUB_REF_NAME != "v$version" ]]; then
    echo "tag $GITHUB_REF_NAME does not match version $version" >&2
    exit 1
fi
for target in ${TARGETS//,/ }; do
    cargo build --release --locked --target "$target"
    dist=target/dist-$target
    rm -rf "$dist"
    mkdir -p "$dist"
    cp "target/$target/release/groovelint" README.md README.de.md CHANGELOG.md LICENSE "$dist"
    # smoke test; an Intel binary need not run on an Apple Silicon runner
    if [[ $target != x86_64-apple-darwin ]]; then "$dist/groovelint" --version; fi
    # speed of the packed binary: static builds have been far slower before
    if [[ $target == *-linux-musl ]]; then
        if [[ ! -d target/bench-lib ]]; then
            cargo run -q --release --locked -p groovelint-testlib -- generate target/bench-lib --tracks 50000
        fi
        for run in 1 2; do
            rm -f target/bench.db*
            echo "first scan, run $run:"
            time "$dist/groovelint" --db target/bench.db scan target/bench-lib
        done
    fi
    file=groovelint-v$version-$target.tar.gz
    tar czf "$file" -C "$dist" .
    shasum -a 256 "$file" >"$file.sha256"
done
# release text: the section of this version
awk -v v="$version" '/^## \[/ { if (f) exit; if (index($0, "## [" v "]") == 1) { f = 1; next } } f' CHANGELOG.md >notes.md
test -s notes.md
