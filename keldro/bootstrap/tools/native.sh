#!/usr/bin/env bash
# Compare independently emitted objects with Rust-built reference programs.
set -euo pipefail
ulimit -c 0
cargo build --locked -p keldro -p keldro-clif
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export LD_LIBRARY_PATH="$PWD/target/debug${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
target/debug/keldro build bootstrap/drivers/object.b -L target/debug -l keldro_clif -o "$work/driver"
for source in examples/mvp.b examples/ownership.b tests/fixtures/native/*.b; do
    base="$work/${source##*/}"
    target/debug/keldro build "$source" -o "$base.rust"
    KELDRO_OBJECT="$base.o" KELDRO_SOURCE="$source" "$work/driver"
    "${CC:-cc}" "$base.o" -o "$base.native"
    "$base.rust" > "$base.expected"
    "$base.native" > "$base.actual"
    cmp "$base.expected" "$base.actual"
    if command -v valgrind >/dev/null; then
        valgrind --quiet --leak-check=full --errors-for-leak-kinds=all --error-exitcode=99 "$base.native" >/dev/null
    fi
    echo "Matched $source"
done
printf '35\n' | cmp - "$work/mvp.b.actual"
printf 'declare main() { const s = [1, 2, 3] }\n' > "$work/reject.b"
if KELDRO_SOURCE="$work/reject.b" KELDRO_OBJECT="$work/reject.o" "$work/driver" >"$work/log" 2>&1; then
    exit 1
fi
grep -q 'unsupported' "$work/log"
test ! -e "$work/reject.o"
