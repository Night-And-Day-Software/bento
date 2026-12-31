#!/usr/bin/env bash
# Exercise the linking driver before the full command-line bootstrap.
set -euo pipefail
cargo build --locked -p keldro -p keldro-clif
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export LD_LIBRARY_PATH="$PWD/target/debug${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export KELDRO_CC="$(command -v cc)"
source=bootstrap/drivers/build.b
target/debug/keldro build "$source" -L target/debug -l keldro_clif -o "$work/first"
previous="$work/first"
for stage in second third; do
    mkdir "$work/$stage"
    driver="$work/$stage/build"
    KELDRO_SOURCE="$source" KELDRO_OUTPUT="$driver" KELDRO_BRIDGE="$PWD/target/debug" "$previous"
    KELDRO_SOURCE=examples/mvp.b KELDRO_OUTPUT="$work/$stage/mvp" "$driver"
    env -i "$work/$stage/mvp" >"$work/$stage/out"
    printf '35\n' | cmp - "$work/$stage/out"
    sha256sum "$driver" "$work/$stage/mvp"
    previous=$driver
done
cmp "$work/second/build" "$work/third/build"
cmp "$work/second/mvp" "$work/third/mvp"
