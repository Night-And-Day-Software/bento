#!/usr/bin/env bash
set -euo pipefail
cargo build --locked -p parcel -p parcel-clif
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export LD_LIBRARY_PATH="$PWD/target/debug${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export PARCEL_CC=$(command -v cc)
target/debug/parcel build compiler/drivers/build.parcel -L target/debug -l parcel_clif -o "$work/build"
if command -v parcel >/dev/null; then echo 'remove parcel from PATH' >&2; exit 1; fi
for f in examples/mvp.parcel examples/generics.parcel tests/fixtures/native/destructors.parcel; do
    base="$work/$(basename "$f") program"
    target/debug/parcel build "$f" -o "$base.ref"
    "$base.ref" >"$base.expected"
    PARCEL_SOURCE="$f" PARCEL_OUTPUT="$base" "$work/build"
    env -i "$base" >"$base.actual"
    cmp "$base.expected" "$base.actual"
    echo "Linked and matched $f"
done
printf '35\n' | cmp - "$work/mvp.parcel program.actual"
cp examples/mvp.parcel "$work/input.parcel"
export PARCEL_SOURCE="$work/input.parcel"
if PARCEL_OUTPUT="$work/input.parcel" "$work/build" >"$work/log"; then exit 1; fi
cmp examples/mvp.parcel "$work/input.parcel"
echo original >"$work/old"
if PARCEL_OUTPUT="$work/old" PARCEL_CC="$work/missing-cc" "$work/build" >"$work/log"; then exit 1; fi
grep -q 'linker .* exited with status' "$work/log"
grep -qx original "$work/old"
test -z "$(find "$work" -name '*.tmp-*' -print -quit)"
cat >"$work/unresolved.parcel" <<'SOURCE'
extern "C" { declare parcelMissingLibrarySymbol():int }
declare main() { unsafe { parcelMissingLibrarySymbol() } }
SOURCE
if PARCEL_SOURCE="$work/unresolved.parcel" PARCEL_OUTPUT="$work/old" "$work/build" >"$work/log" 2>&1; then exit 1; fi
grep -q parcelMissingLibrarySymbol "$work/log"
grep -q 'linker .* exited with status' "$work/log"
grep -qx original "$work/old"
test -z "$(find "$work" -name '*.tmp-*' -print -quit)"
echo 'Source protection, failed spawn, missing symbol and cleanup passed'
