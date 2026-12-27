#!/usr/bin/env bash
# Brings the formula in the Homebrew tap up to date. Needs TAP_KEY, a deploy key of the tap.
set -euo pipefail
if [[ -z ${TAP_KEY:-} ]]; then
    echo "::notice::no secret TAP_KEY, the Homebrew tap stays as it is"
    exit 0
fi
version=${GITHUB_REF_NAME#v}
sum() { cut -d' ' -f1 "groovelint-v$version-$1.tar.gz.sha256"; }
formula=$(packaging/homebrew/formula.sh "$version" "$(sum aarch64-apple-darwin)" "$(sum x86_64-apple-darwin)")
ruby -c <<<"$formula"
work=$(mktemp -d)
(umask 077 && printf '%s\n' "$TAP_KEY" >"$work/key")
# the keys of GitHub, as it publishes them, instead of trusting whoever answers
gh api meta --jq '.ssh_keys[] | "github.com " + .' >"$work/hosts"
export GIT_SSH_COMMAND="ssh -i $work/key -o IdentitiesOnly=yes -o UserKnownHostsFile=$work/hosts"
git clone -q --depth 1 "git@github.com:$GITHUB_REPOSITORY_OWNER/homebrew-tap.git" "$work/tap"
mkdir -p "$work/tap/Formula"
there=$(sed -n 's/^  version "\(.*\)"$/\1/p' "$work/tap/Formula/groovelint.rb" 2>/dev/null || true)
if [[ -n $there && $(printf '%s\n' "$there" "$version" | sort -V | tail -n 1) != "$version" ]]; then
    echo "the tap has $there already"
    exit 0
fi
printf '%s\n' "$formula" >"$work/tap/Formula/groovelint.rb"
cd "$work/tap"
git add Formula/groovelint.rb
if git diff --cached --quiet; then echo "nothing new"; exit 0; fi
git -c user.name="github-actions[bot]" -c user.email="41898282+github-actions[bot]@users.noreply.github.com" \
    commit -q -m "groovelint $version"
git push -q
