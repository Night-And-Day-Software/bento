#!/usr/bin/env bash
set -euo pipefail
ulimit -c 0
compiler=${1:-target/bootstrap/parcel}
compiler=$(realpath "$compiler")
bash tools/bootstrap/formatter.sh "$compiler"
bash tools/bootstrap/diagnostics.sh "$compiler"
bash tools/bootstrap/incremental.sh "$compiler"
bash tools/bootstrap/debug.sh "$compiler"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
env -i "$compiler" --version | grep -qx "parcel 0.1.0"
unset LD_LIBRARY_PATH
PARCEL_CC="$(command -v cc)"
export PARCEL_CC
"$compiler" --help | grep -q 'check|build|run|test'
"$compiler" --version | grep -qx 'parcel 0.1.0'
"$compiler" check examples/mvp.parcel
root=$PWD
(
    export PARCEL_RUNTIME="$root/std/runtime/host.c" PARCEL_STDLIB="$root/std"
    cd "$work"
    "$compiler" build "$root/examples/mvp.parcel"
    ./mvp >default.out
    printf '35\n' | cmp - default.out
)
"$compiler" build examples/mvp.parcel -o "$work/program with spaces"
env -i "$work/program with spaces" >"$work/out"
printf '35\n' | cmp - "$work/out"
"$compiler" run examples/mvp.parcel >"$work/out"
printf '35\n' | cmp - "$work/out"
printf 'declare main() {\n    const n:int = false\n}\n' >"$work/fail.parcel"
if "$compiler" check "$work/fail.parcel" >"$work/error"; then exit 1; fi
grep -q 'fail.parcel:2:' "$work/error"
cat >"$work/suite.parcel" <<'SOURCE'
@bake(std.io)
declare main() { io.println(35) }
declare test "first" { assert(false) }
declare test "second" { assert(true) }
SOURCE
if "$compiler" test "$work/suite.parcel" >"$work/report"; then exit 1; fi
grep -q 'second.* ok' "$work/report"
grep -qx '1 passed, 1 failed' "$work/report"
"$compiler" build "$work/suite.parcel" -o "$work/production"
"$work/production" >"$work/out"
printf '35\n' | cmp - "$work/out"
"$compiler" test examples/tests.parcel | grep -qx '2 passed, 0 failed'
for invalid in 'fmt.format("{}")' 'fmt.format("no fields", 1)' '"{1:04Q}"'; do
    printf '@bake(std.fmt)\ndeclare main() { const result_text = %s }\n' "$invalid" >"$work/format.parcel"
    if "$compiler" check "$work/format.parcel" >"$work/error"; then exit 1; fi
    grep -q "format.parcel:2:" "$work/error"
done
echo "CLI command and isolation checks passed"
