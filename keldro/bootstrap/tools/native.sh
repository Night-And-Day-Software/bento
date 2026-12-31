#!/usr/bin/env bash
# Compare independently emitted objects with Rust-built reference programs.
set -euo pipefail
ulimit -c 0
cargo build --locked -p keldro -p keldro-clif
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export LD_LIBRARY_PATH="$PWD/target/debug${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
target/debug/keldro build bootstrap/drivers/object.b -L target/debug -l keldro_clif -o "$work/driver"
for source in examples/mvp.b examples/ownership.b examples/ownership_flow.b examples/aggregates.b examples/counter.b examples/ffi.b examples/ffi_out.b examples/generics.b tests/fixtures/native/*.b; do
    base="$work/${source////_}"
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
printf '35\n' | cmp - "$work/examples_mvp.b.actual"
printf 'declare main() { const s = 1; const t = "{s:04Q}" }\n' > "$work/reject.b"
if KELDRO_SOURCE="$work/reject.b" KELDRO_OBJECT="$work/reject.o" "$work/driver" >"$work/log" 2>&1; then
    exit 1
fi
grep -q 'unsupported' "$work/log"
test ! -e "$work/reject.o"

# The Rust and Keldro versions must both trap, including at narrower widths.
for statement in 'test.assert_eq(1, 2)' 'var n:u128 = 340282366920938463463374607431768211455; n *= 2' 'var xs = List<int>.new(); const y = xs.get(0)' 'panic("failed")' 'const xs = [1, 2]; const i = 2; const y = xs[i]' 'var x:u8 = 255; x += 1' 'const x:int = -1; const y = x as u32' 'const x:i16 = 128; const y = x as i8' 'const x:u8 = 1; const y = x << 8' 'const n = 55296; const y = n as char'; do
    base=$(mktemp -d "$work/trap.XXXXXX")/program
    printf '@bake(std.test)\ndeclare main() { %s }\n' "$statement" > "$base.b"
    target/debug/keldro build "$base.b" -o "$base.rust"
    KELDRO_OBJECT="$base.o" KELDRO_SOURCE="$base.b" "$work/driver"
    "${CC:-cc}" "$base.o" -o "$base.native"
    python3 - "$base" <<'PY'
import subprocess
import sys

runs = [subprocess.run([sys.argv[1] + suffix], capture_output=True) for suffix in (".rust", ".native")]
codes = [run.returncode for run in runs]
if runs[0].stderr != runs[1].stderr or runs[0].stdout != runs[1].stdout:
    raise SystemExit(f"trap output mismatch {runs}")
if codes[0] >= 0 or codes[0] != codes[1]:
    raise SystemExit(f"trap mismatch {codes}")
PY
done
