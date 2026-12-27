#!/usr/bin/env bash
# Pushes both images for amd64 and arm64 to ghcr.io.
set -euo pipefail
image=ghcr.io/${GITHUB_REPOSITORY,,}
if [[ $GITHUB_REF_TYPE == tag ]]; then
    version=${GITHUB_REF_NAME#v}
    tags=(-t "$image:$version" -t "$image:${version%.*}" -t "$image:latest")
elif [[ $GITHUB_REF_NAME == main ]]; then
    version=$GITHUB_SHA
    tags=(-t "$image:edge")
else
    echo "nothing to push for $GITHUB_REF_NAME"
    exit 0
fi
docker login ghcr.io -u "$GITHUB_ACTOR" --password-stdin <<<"$TOKEN"
# the default builder cannot do several platforms
docker buildx create --use >/dev/null
build() {
    docker buildx build --push --platform linux/amd64,linux/arm64 "$@" \
        --label "org.opencontainers.image.source=https://github.com/$GITHUB_REPOSITORY" \
        --label "org.opencontainers.image.version=$version" \
        --label "org.opencontainers.image.licenses=Apache-2.0" \
        --label "org.opencontainers.image.description=Checks, tags, sorts and looks after your music library, with preview and undo" .
}
build "${tags[@]}"
# the same tags with "-rclone" at the end
for i in "${!tags[@]}"; do
    if [[ ${tags[i]} != -t ]]; then tags[i]+=-rclone; fi
done
build --target with-rclone "${tags[@]}"
