#!/usr/bin/env bash
# Run in the Docker development shell. Use the same source and bridge for both compilers.
set -euo pipefail
cd "$(dirname "$0")/../.."
if (( $# == 0 )); then set -- target/bootstrap/parcel; fi
export PARCEL_CC
PARCEL_CC=$(command -v "${PARCEL_CC:-cc}")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
entry=compiler/cli/main.parcel
TIMEFORMAT='wall=%3Rs user=%3Us system=%3Ss'
for compiler in "$@"; do
    echo "$compiler check"
    time "$compiler" check "$entry"
    echo "$compiler uncached self-build"
    time "$compiler" build --no-incremental "$entry" -L target/bootstrap -l parcel_clif -o "$work/parcel"
    LD_LIBRARY_PATH="$PWD/target/bootstrap" "$work/parcel" run examples/mvp.parcel >"$work/out"
    printf '35\n' | cmp - "$work/out"
done
