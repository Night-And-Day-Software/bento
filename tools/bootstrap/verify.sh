#!/usr/bin/env bash
# Run from the workspace after building the Rust compiler.
set -euo pipefail
compiler=target/debug/parcel
bash tools/bootstrap/formatter.sh "$compiler"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
for suite in examples/{*_tests,tests}.parcel compiler/tests/*.parcel; do
    "$compiler" test "$suite"
done
"$compiler" build examples/mvp.parcel -o "$work/mvp"
"$work/mvp" > "$work/output"
printf '35\n' | cmp - "$work/output"
"$compiler" build compiler/drivers/check.parcel -o "$work/check"
python3 tests/ownership_sequences.py "$compiler" --mir-driver "$work/check"
python3 tests/cleanup_paths.py "$compiler" "$work/check"
for source in compiler/*/*.parcel; do
    echo "Checking $source"
    PARCEL_MIR=1 PARCEL_SOURCE="$source" "$work/check" > "$work/mir"
    if grep '^Error' "$work/mir" || ! grep -q '^0 ' "$work/mir"; then
        exit 1
    fi
done
echo "All bootstrap sources checked"
