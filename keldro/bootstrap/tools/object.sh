#!/usr/bin/env bash
# Exercise the object emitter as both input and output. Linking remains external.
set -euo pipefail
ulimit -c 0
cargo build --locked -p keldro -p keldro-clif
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export LD_LIBRARY_PATH="$PWD/target/debug${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
source=bootstrap/drivers/object.b
target/debug/keldro build "$source" -L target/debug -l keldro_clif -o "$work/first"
KELDRO_SOURCE=$source KELDRO_OBJECT="$work/emitter.o" "$work/first"
"${CC:-cc}" "$work/emitter.o" libraries/host.c -L target/debug -lkeldro_clif -o "$work/second"
for file in examples/mvp.b examples/generics.b tests/fixtures/native/destructors.b; do
    name=$(basename "$file")
    target/debug/keldro build "$file" -o "$work/$name.reference"
    "$work/$name.reference" >"$work/$name.expected"
    for stage in first second; do
        base="$work/$name.$stage"
        env -i LD_LIBRARY_PATH="$LD_LIBRARY_PATH" KELDRO_SOURCE="$file" KELDRO_OBJECT="$base.o" "$work/$stage"
        "${CC:-cc}" "$base.o" -o "$base"
        "$base" >"$base.out"
        cmp "$work/$name.expected" "$base.out"
    done
    cmp "$work/$name.first.o" "$work/$name.second.o"
    echo "Matched emitter objects and native output for $file"
done
printf '35\n' | cmp - "$work/mvp.b.second.out"
