#!/usr/bin/env bash
set -euo pipefail
cargo build --locked -p keldro -p keldro-clif
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export LD_LIBRARY_PATH="$PWD/target/debug${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export KELDRO_CC=$(command -v cc)
target/debug/keldro build bootstrap/drivers/build.b -L target/debug -l keldro_clif -o "$work/build"
if command -v keldro >/dev/null; then echo 'remove keldro from PATH' >&2; exit 1; fi
for f in examples/mvp.b examples/generics.b tests/fixtures/native/destructors.b; do
    base="$work/$(basename "$f") program"
    target/debug/keldro build "$f" -o "$base.ref"
    "$base.ref" >"$base.expected"
    KELDRO_SOURCE="$f" KELDRO_OUTPUT="$base" "$work/build"
    env -i "$base" >"$base.actual"
    cmp "$base.expected" "$base.actual"
    echo "Linked and matched $f"
done
printf '35\n' | cmp - "$work/mvp.b program.actual"
cp examples/mvp.b "$work/input.b"
export KELDRO_SOURCE="$work/input.b"
if KELDRO_OUTPUT="$work/input.b" "$work/build" >"$work/log"; then exit 1; fi
cmp examples/mvp.b "$work/input.b"
echo original >"$work/old"
if KELDRO_OUTPUT="$work/old" KELDRO_CC="$work/missing-cc" "$work/build" >"$work/log"; then exit 1; fi
grep -q 'linker .* exited with status' "$work/log"
grep -qx original "$work/old"
test -z "$(find "$work" -name '*.tmp-*' -print -quit)"
cat >"$work/unresolved.b" <<'SOURCE'
extern "C" { declare keldroMissingLibrarySymbol():int }
declare main() { unsafe { keldroMissingLibrarySymbol() } }
SOURCE
if KELDRO_SOURCE="$work/unresolved.b" KELDRO_OUTPUT="$work/old" "$work/build" >"$work/log" 2>&1; then exit 1; fi
grep -q keldroMissingLibrarySymbol "$work/log"
grep -q 'linker .* exited with status' "$work/log"
grep -qx original "$work/old"
test -z "$(find "$work" -name '*.tmp-*' -print -quit)"
echo 'Source protection, failed spawn, missing symbol and cleanup passed'
