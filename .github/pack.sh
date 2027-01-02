#!/usr/bin/env bash
# Builds and packs the release files for all TARGETS (comma separated).
set -euo pipefail
version=$(cargo pkgid -p groovelint | sed 's/.*[#@]//')
if [[ ${GITHUB_REF_TYPE:-} == tag && $GITHUB_REF_NAME != "v$version" ]]; then
    echo "tag $GITHUB_REF_NAME does not match version $version" >&2
    exit 1
fi
host=$(rustc -vV | sed -n 's/^host: //p')
for target in ${TARGETS//,/ }; do
    cargo build --release --locked --target "$target"
    dist=target/dist-$target
    rm -rf "$dist"
    mkdir -p "$dist"
    cp "target/$target/release/groovelint" README.md README.de.md CHANGELOG.md CHANGELOG.de.md LICENSE "$dist"
    for page in groovelint.1 groovelint.de.1; do packaging/man/fill.sh "$page" "$version" >"$dist/$page"; done
    # smoke test, where this computer can run it
    if [[ ${target%%-*} == "${host%%-*}" ]]; then "$dist/groovelint" --version; fi
    # Apple Silicon refuses programs without a valid signature, the linker makes one
    if [[ $target == aarch64-apple-darwin ]]; then codesign --verify --verbose "$dist/groovelint"; fi
    # speed of the packed binary: static builds have been far slower before
    if [[ $target == *-linux-musl ]]; then
        if [[ ! -d target/bench-lib ]]; then
            # only makes files, so it need not be fast
            CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 \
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
    case $target in
        x86_64-unknown-linux-musl) arch=amd64 ;;
        aarch64-unknown-linux-musl) arch=arm64 ;;
        *) continue ;;
    esac
    packaging/deb/build.sh "$dist/groovelint" "$version" "$arch"
    shasum -a 256 "groovelint_${version}_$arch.deb" >"groovelint_${version}_$arch.deb.sha256"
done
# release text: the section of this version
awk -v v="$version" '/^## \[/ { if (f) exit; if (index($0, "## [" v "]") == 1) { f = 1; next } } f' CHANGELOG.md >notes.md
test -s notes.md
