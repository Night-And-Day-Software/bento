#!/usr/bin/env bash
# Run from the workspace after building the Rust compiler.
set -euo pipefail
compiler=target/debug/keldro
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
for suite in examples/{*_tests,tests}.b bootstrap/tests/*.b; do
    "$compiler" test "$suite"
done
"$compiler" build examples/mvp.b -o "$work/mvp"
"$work/mvp" > "$work/output"
printf '35\n' | cmp - "$work/output"
"$compiler" build bootstrap/drivers/check.b -o "$work/check"
python3 tests/ownership_sequences.py "$compiler" --mir-driver "$work/check"
python3 tests/cleanup_paths.py "$compiler" "$work/check"
for source in bootstrap/*/*.b; do
    echo "Checking $source"
    KELDRO_MIR=1 KELDRO_SOURCE="$source" "$work/check" > "$work/mir"
    if grep '^Error' "$work/mir" || ! grep -q '^0 ' "$work/mir"; then
        exit 1
    fi
done
echo "All bootstrap sources checked"
