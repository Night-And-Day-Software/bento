#!/usr/bin/env bash
# Compare independently compiled frontend drivers with the Rust-built drivers.
set -euo pipefail
ulimit -c 0
cargo build --locked -p parcel -p parcel-clif
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export LD_LIBRARY_PATH="$PWD/target/debug${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
target/debug/parcel build compiler/drivers/object.parcel -L target/debug -l parcel_clif -o "$work/driver"
"${CC:-cc}" -c std/runtime/host.c -o "$work/host.o"
for stage in main parse check; do
    source="compiler/drivers/$stage.parcel"
    target/debug/parcel build "$source" -o "$work/$stage.rust"
    PARCEL_SOURCE="$source" PARCEL_OBJECT="$work/$stage.o" "$work/driver"
    "${CC:-cc}" "$work/$stage.o" "$work/host.o" -o "$work/$stage.native"
    files=(examples/mvp.parcel examples/generics.parcel compiler/codegen/native.parcel)
    if [[ $stage == check ]]; then
        export PARCEL_MIR=1
        files=(examples/mvp.parcel examples/generics.parcel tests/fixtures/native/closures.parcel compiler/drivers/main.parcel)
    fi
    for file in "${files[@]}"; do
        PARCEL_SOURCE="$file" "$work/$stage.rust" >"$work/expected"
        PARCEL_SOURCE="$file" "$work/$stage.native" >"$work/actual"
        cmp "$work/expected" "$work/actual"
        echo "Matched $stage on $file"
    done
    if command -v valgrind >/dev/null; then
        PARCEL_SOURCE=examples/mvp.parcel valgrind --quiet --leak-check=full --errors-for-leak-kinds=all --error-exitcode=99 "$work/$stage.native" >/dev/null
    fi
done
