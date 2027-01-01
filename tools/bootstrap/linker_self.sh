#!/usr/bin/env bash
# Exercise the linking driver before the full command-line bootstrap.
set -euo pipefail
cargo build --locked -p parcel -p parcel-clif
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export LD_LIBRARY_PATH="$PWD/target/debug${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export PARCEL_CC="$(command -v cc)"
source=compiler/drivers/build.parcel
target/debug/parcel build "$source" -L target/debug -l parcel_clif -o "$work/first"
previous="$work/first"
for stage in second third; do
    mkdir "$work/$stage"
    driver="$work/$stage/build"
    PARCEL_SOURCE="$source" PARCEL_OUTPUT="$driver" PARCEL_BRIDGE="$PWD/target/debug" "$previous"
    PARCEL_SOURCE=examples/mvp.parcel PARCEL_OUTPUT="$work/$stage/mvp" "$driver"
    env -i "$work/$stage/mvp" >"$work/$stage/out"
    printf '35\n' | cmp - "$work/$stage/out"
    sha256sum "$driver" "$work/$stage/mvp"
    previous=$driver
done
cmp "$work/second/build" "$work/third/build"
cmp "$work/second/mvp" "$work/third/mvp"
