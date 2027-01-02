#!/usr/bin/env bash
# Build only the toolchain. Mount the checkout and preserve host file ownership.
set -euo pipefail
cd "$(dirname "$0")/.."
image=parcel-dev:local
docker build --platform linux/amd64 -t "$image" - < Dockerfile
args=(--rm -i --platform linux/amd64 --user "$(id -u):$(id -g)"
      --mount "type=bind,src=$PWD,dst=/workspace"
      -e HOME=/tmp -e CARGO_HOME=/workspace/target/docker-cargo)
if [[ -t 0 && -t 1 ]]; then args+=(-t); fi
# A linked checkout points at its main repository's metadata outside this tree.
if [[ -f .git ]]; then
    common=$(git rev-parse --path-format=absolute --git-common-dir)
    args+=(--mount "type=bind,src=$common,dst=$common,readonly")
fi
if [[ -n ${PARCEL_SEED:-} ]]; then
    seed_dir=$(cd "$(dirname "$PARCEL_SEED")" && pwd)
    args+=(--mount "type=bind,src=$seed_dir,dst=/seed,readonly"
           -e "PARCEL_SEED=/seed/$(basename "$PARCEL_SEED")")
fi
exec docker run "${args[@]}" "$image" "$@"
