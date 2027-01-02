#!/usr/bin/env bash
set -euo pipefail
ulimit -c 0
compiler=${1:-target/bootstrap/parcel}
compiler=$(realpath "$compiler")
bash tools/bootstrap/tooling.sh "$compiler"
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
bash tools/bootstrap/native_files.sh "$compiler"
"$compiler" --help | grep -q 'check|build|run|test'
"$compiler" --version | grep -qx 'parcel 0.1.0'
"$compiler" check examples/mvp.parcel
cat >"$work/output.parcel" <<'SOURCE'
@bake(std.io)
declare main() {
    io.println("")
    io.println("café")
    io.println('🦀')
    io.println(true)
    io.println(false)
    io.println(-42)
    io.println(1.25)
}
SOURCE
"$compiler" build "$work/output.parcel" -o "$work/output"
"$work/output" >"$work/out"
printf '\ncafé\n🦀\ntrue\nfalse\n-42\n1.25\n' | cmp - "$work/out"
if [[ $(uname -sm) == "Linux x86_64" ]]; then
    nm -u "$work/output" >"$work/imports"
    readelf -l "$work/output" >"$work/headers"
    if [[ -s $work/imports ]] || grep -q INTERP "$work/headers"; then
        echo 'unexpected imports or interpreter in standalone program' >&2
        exit 1
    fi
fi
if getconf GNU_LIBC_VERSION >/dev/null 2>&1; then
    "$compiler" run examples/cli.parcel -- --greeting="Hi there" 雪 "" -- --release -v >"$work/out"
    printf "Hi there, 雪!\nHi there, !\nHi there, --release!\nHi there, -v!\n" | cmp - "$work/out"
fi
"$compiler" run examples/stdlib.parcel >"$work/out"
printf 'Hello, Parcel\n42\n7\n10\n1.41421356237309\n' | cmp - "$work/out"
cat >"$work/float.parcel" <<'SOURCE'
@bake(std.io)
declare main() {
    const small:f32 = 1.23456789
    io.println(small)
    io.println(-2.5)
    io.println("{small}")
    io.println("{2.5:.0} {3.5:.0} {-0.0:.1} {9.999:.2E}")
}
SOURCE
"$compiler" run "$work/float.parcel" >"$work/out"
printf '1.234568\n-2.5\n1.234568\n2 4 -0.0 1.00E+01\n' | cmp - "$work/out"
cat >"$work/overflow.parcel" <<'SOURCE'
declare main() {
    const huge:f32 = 3.5e38
}
SOURCE
if "$compiler" build "$work/overflow.parcel" -o "$work/overflow" >"$work/error" 2>&1; then
    echo 'accepted overflowing f32' >&2
    exit 1
fi
grep -q 'out-of-range decimal' "$work/error"
cat >"$work/stdio.parcel" <<'SOURCE'
declare extern "C" puts(text:cstr):i32
declare main() { unsafe { puts(c"flushed") } }
SOURCE
"$compiler" run "$work/stdio.parcel" >"$work/out"
printf 'flushed\n' | cmp - "$work/out"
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
