#!/usr/bin/env bash
# Publishes both crates on crates.io. Needs CARGO_REGISTRY_TOKEN.
# A version there can never be replaced, so what is there already is left out.
set -euo pipefail
if [[ -z ${CARGO_REGISTRY_TOKEN:-} ]]; then
    echo "::notice::no secret CARGO_REGISTRY_TOKEN, nothing is published on crates.io"
    exit 0
fi
version=$(cargo pkgid -p groovelint | sed 's/.*[#@]//')
if [[ $GITHUB_REF_NAME != "v$version" ]]; then
    echo "tag $GITHUB_REF_NAME does not match version $version" >&2
    exit 1
fi
new=()
for name in groovelint-core groovelint; do
    code=$(curl -sS -o index.json -w '%{http_code}' "https://index.crates.io/gr/oo/$name")
    case $code in
        200) if jq -e --arg v "$version" 'select(.vers == $v)' index.json >/dev/null; then
                echo "$name $version is there already"
                continue
            fi ;;
        404) ;; # the first version
        *) echo "crates.io answers with $code" >&2; exit 1 ;;
    esac
    new+=(-p "$name")
done
rm -f index.json
if [[ ${#new[@]} -gt 0 ]]; then
    # the job "lint" has built exactly this
    cargo publish --locked --no-verify "${new[@]}"
fi
