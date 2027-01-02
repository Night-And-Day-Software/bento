#!/usr/bin/env bash
# Run after cli.sh --llvm. Only this compiler depends on libLLVM.
set -euo pipefail
ulimit -c 0
cd "$(dirname "$0")/../.."
compiler=$(realpath "${1:-target/llvm/parcel}")
PARCEL_CC=$(command -v "${PARCEL_CC:-cc}")
export PARCEL_CC
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

readelf -d "$compiler" >"$work/deps"
grep -q 'NEEDED.*libLLVM' "$work/deps"
if grep -q 'parcel_clif' "$work/deps"; then exit 1; fi
nm -u "$compiler" >"$work/imports"
if grep -q ' U kc_' "$work/imports"; then exit 1; fi

"$compiler" build -g examples/mvp.parcel -o "$work/mvp"
readelf --debug-dump=decodedline "$work/mvp" >"$work/lines"
readelf --debug-dump=info "$work/mvp" >"$work/info"
grep -Eq 'mvp.parcel +3 ' "$work/lines"
grep -Eq 'DW_AT_name .*: add$' "$work/info"
grep -Eq 'DW_AT_name .*: y$' "$work/info"
grep -q 'DW_OP_fbreg' "$work/info"
readelf -d "$work/mvp" >"$work/deps"
if grep -q NEEDED "$work/deps"; then exit 1; fi
printf '35\n' | cmp - <(env -i "$work/mvp")

cat >"$work/round.parcel" <<'SOURCE'
@bake(std.io)
declare main() {
    const x:f32 = 1.00000005960464477539062501
    if x > 1.0 { io.println(35) }
}
SOURCE
printf '35\n' | cmp - <("$compiler" run --release "$work/round.parcel")
printf 'declare main() { const x:f32 = 3.5e38 }\n' >"$work/bad.parcel"
if "$compiler" build "$work/bad.parcel" -o "$work/bad" >"$work/error" 2>&1; then exit 1; fi
grep -q 'out-of-range decimal' "$work/error"
test ! -e "$work/bad"

for src in 'var x:u8 = 255; x += 1' 'var x:int = 0; const y = 1 / x' \
    'var x:int = 9223372036854775807; x += 1' 'var xs = List<int>.new(); const v = xs.get(0)'; do
    printf 'declare main() { %s }\n' "$src" >"$work/trap.parcel"
    "$compiler" build --release "$work/trap.parcel" -o "$work/trap"
    python3 - "$work/trap" <<'PY'
import subprocess
import sys
if subprocess.run([sys.argv[1]]).returncode >= 0:
    raise SystemExit("missing native trap")
PY
done
bash tools/bootstrap/native_files.sh "$compiler"
echo 'LLVM linking, debug, rounding, traps and filesystem checks passed'
