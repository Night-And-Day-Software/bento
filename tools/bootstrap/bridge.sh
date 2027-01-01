#!/usr/bin/env bash
# Host smoke test for Linux x86-64. Run from the workspace.
set -euo pipefail
cargo build --locked -p parcel -p parcel-clif
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export LD_LIBRARY_PATH="$PWD/target/debug${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
target/debug/parcel build compiler/drivers/bridge.parcel -L target/debug -l parcel_clif -o "$work/driver"
PARCEL_OBJECT="$work/test.o" "$work/driver"
"${CC:-cc}" "$work/test.o" -o "$work/program"
status=0
"$work/program" > "$work/stdout" || status=$?
test "$status" = 35
printf 'bridge\n' | cmp - "$work/stdout"
echo "Cranelift object linked and executed"
