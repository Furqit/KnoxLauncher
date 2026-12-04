#!/usr/bin/env bash
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
if [ -n "${1:-}" ]; then
    echo "unknown option: $1" >&2
    exit 2
fi

if [ -n "${KNOX_CONTAINER_RUNNER:-}" ]; then
    runner=$KNOX_CONTAINER_RUNNER
elif command -v podman >/dev/null 2>&1; then
    runner=podman
elif command -v docker >/dev/null 2>&1; then
    runner=docker
else
    echo "podman or docker is required" >&2
    exit 1
fi

suffix=:Z
if [ "$runner" = docker ]; then
    suffix=
fi

env_args=()
if [ -n "${KNOX_UPDATE_REPO:-}" ]; then
    env_args+=(-e "KNOX_UPDATE_REPO=$KNOX_UPDATE_REPO")
fi

image=${KNOX_BUILD_IMAGE:-knox-linux-build:bookworm}
"$runner" build -f "$root/scripts/linux-build.Dockerfile" -t "$image" "$root"
"$runner" run --rm \
    -e CARGO_HOME=/src/target/container-cargo \
    -e CARGO_TARGET_DIR=/src/target/debian12 \
    "${env_args[@]}" \
    -v "$root:/src$suffix" \
    -w /src \
    "$image" \
    cargo build --release --locked --features steam,x11 \
        --bin knox-launcher --bin knox-steam
echo "$root/target/debian12/release"
