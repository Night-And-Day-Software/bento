#!/usr/bin/env bash
set -euo pipefail
ulimit -c 0
compiler=${1:-target/bootstrap/keldro}
compiler=$(realpath "$compiler")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export LD_LIBRARY_PATH="$PWD/target/debug${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export KELDRO_CC="$(command -v cc)"
"$compiler" --help | grep -q 'check|build|run|test'
"$compiler" --version | grep -qx 'keldro 0.1.0'
"$compiler" check examples/mvp.b
root=$PWD
(
    export KELDRO_RUNTIME="$root/libraries/host.c" KELDRO_STDLIB="$root/libraries/std"
    cd "$work"
    "$compiler" build "$root/examples/mvp.b"
    ./mvp >default.out
    printf '35\n' | cmp - default.out
)
"$compiler" build examples/mvp.b -o "$work/program with spaces"
env -i "$work/program with spaces" >"$work/out"
printf '35\n' | cmp - "$work/out"
"$compiler" run examples/mvp.b >"$work/out"
printf '35\n' | cmp - "$work/out"
printf 'declare main() {\n    const n:int = false\n}\n' >"$work/fail.b"
if "$compiler" check "$work/fail.b" >"$work/error"; then exit 1; fi
grep -q 'fail.b:2:' "$work/error"
cat >"$work/suite.b" <<'SOURCE'
declare test "first" { assert(false) }
declare test "second" { assert(true) }
SOURCE
if "$compiler" test "$work/suite.b" >"$work/report"; then exit 1; fi
grep -q 'second.* ok' "$work/report"
grep -qx '1 passed, 1 failed' "$work/report"
"$compiler" test examples/tests.b | grep -qx '2 passed, 0 failed'
for invalid in 'fmt.format("{}")' 'fmt.format("no fields", 1)' '"{1:04Q}"'; do
    printf '@bake(std.fmt)\ndeclare main() { const result_text = %s }\n' "$invalid" >"$work/format.b"
    if "$compiler" check "$work/format.b" >"$work/error"; then exit 1; fi
    grep -q "format.b:2:" "$work/error"
done
echo "CLI command and isolation checks passed"
