#!/usr/bin/env bash
# Exercise the object emitter as both input and output. Linking remains external.
set -euo pipefail
ulimit -c 0
cargo build --locked -p parcel -p parcel-clif
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export LD_LIBRARY_PATH="$PWD/target/debug${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
source=compiler/drivers/object.parcel
target/debug/parcel build "$source" -L target/debug -l parcel_clif -o "$work/first"
PARCEL_SOURCE=$source PARCEL_OBJECT="$work/emitter.o" "$work/first"
"${CC:-cc}" "$work/emitter.o" std/runtime/host.c -L target/debug -lparcel_clif -o "$work/second"
for file in examples/mvp.parcel examples/generics.parcel tests/fixtures/native/destructors.parcel; do
    name=$(basename "$file")
    target/debug/parcel build "$file" -o "$work/$name.reference"
    "$work/$name.reference" >"$work/$name.expected"
    for stage in first second; do
        base="$work/$name.$stage"
        env -i LD_LIBRARY_PATH="$LD_LIBRARY_PATH" PARCEL_SOURCE="$file" PARCEL_OBJECT="$base.o" "$work/$stage"
        "${CC:-cc}" "$base.o" std/runtime/heap.c -o "$base"
        "$base" >"$base.out"
        cmp "$work/$name.expected" "$base.out"
    done
    cmp "$work/$name.first.o" "$work/$name.second.o"
    echo "Matched emitter objects and native output for $file"
done
printf '35\n' | cmp - "$work/mvp.parcel.second.out"
