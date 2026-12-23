#!/usr/bin/env bash
# Brings the milestones and issues on GitHub in line with .github/milestones.json.
# Creates what is missing and closes what is done; never deletes or reopens.
set -euo pipefail
cd "$(dirname "$0")"
repo=${GITHUB_REPOSITORY:-$(gh repo view --json nameWithOwner --jq .nameWithOwner)}
api=repos/$repo

milestones=$(gh api "$api/milestones?state=all&per_page=100" --paginate --jq '.[] | {title, number}' | jq -s .)
issues=$(gh api "$api/issues?state=all&per_page=100" --paginate \
    --jq '.[] | select(.pull_request | not) | {title, number, state}' | jq -s .)

jq -c '.[]' milestones.json | while read -r m; do
    title=$(jq -r .title <<<"$m")
    text=$(jq -r .description <<<"$m")
    state=$(jq -r 'if .done then "closed" else "open" end' <<<"$m")
    number=$(jq -r --arg t "$title" '.[] | select(.title == $t) | .number' <<<"$milestones")
    if [[ -z $number ]]; then
        number=$(gh api "$api/milestones" -f title="$title" -f description="$text" --jq .number)
        echo "milestone: $title"
    fi
    gh api -X PATCH "$api/milestones/$number" -f state="$state" -f description="$text" --silent
    jq -c '.issues[]?' <<<"$m" | while read -r i; do
        title=$(jq -r .title <<<"$i")
        known=$(jq -c --arg t "$title" '[.[] | select(.title == $t)][0] // empty' <<<"$issues")
        if [[ -z $known ]]; then
            known=$(gh api "$api/issues" -f title="$title" -f body="$(jq -r .body <<<"$i")" \
                -F milestone="$number" -f 'labels[]=enhancement' --jq '{number, state}')
            echo "  issue: $title"
            sleep 1 # GitHub does not like many at once
        fi
        if jq -e .done <<<"$i" >/dev/null && [[ $(jq -r .state <<<"$known") == open ]]; then
            gh api -X PATCH "$api/issues/$(jq -r .number <<<"$known")" \
                -f state=closed -f state_reason=completed --silent
        fi
    done
done
