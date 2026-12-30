#!/usr/bin/env bash
# Compare independently compiled frontend drivers with the Rust-built drivers.
set -euo pipefail
ulimit -c 0
cargo build --locked -p keldro -p keldro-clif
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export LD_LIBRARY_PATH="$PWD/target/debug${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
target/debug/keldro build bootstrap/drivers/object.b -L target/debug -l keldro_clif -o "$work/driver"
"${CC:-cc}" -c libraries/host.c -o "$work/host.o"
for stage in main parse check; do
    source="bootstrap/drivers/$stage.b"
    target/debug/keldro build "$source" -o "$work/$stage.rust"
    KELDRO_SOURCE="$source" KELDRO_OBJECT="$work/$stage.o" "$work/driver"
    "${CC:-cc}" "$work/$stage.o" "$work/host.o" -o "$work/$stage.native"
    files=(examples/mvp.b examples/generics.b bootstrap/codegen/native.b)
    if [[ $stage == check ]]; then
        export KELDRO_MIR=1
        files=(examples/mvp.b examples/generics.b tests/fixtures/native/closures.b bootstrap/drivers/main.b)
    fi
    for file in "${files[@]}"; do
        KELDRO_SOURCE="$file" "$work/$stage.rust" >"$work/expected"
        KELDRO_SOURCE="$file" "$work/$stage.native" >"$work/actual"
        cmp "$work/expected" "$work/actual"
        echo "Matched $stage on $file"
    done
    if command -v valgrind >/dev/null; then
        KELDRO_SOURCE=examples/mvp.b valgrind --quiet --leak-check=full --errors-for-leak-kinds=all --error-exitcode=99 "$work/$stage.native" >/dev/null
    fi
done
