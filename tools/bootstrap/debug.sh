#!/usr/bin/env bash
# Check line tables independently of ptrace permissions on the build host.
set -euo pipefail
compiler=$(realpath "${1:-target/bootstrap/parcel}")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
if [[ -f std/runtime/host.c ]]; then
    export PARCEL_STDLIB="$PWD/std" PARCEL_RUNTIME="$PWD/std/runtime/host.c"
    export PARCEL_NET_RUNTIME="$PWD/std/runtime/net.c"
fi
PARCEL_CC=$(command -v cc)
export PARCEL_CC
cp "$(dirname "$0")/../../examples/mvp.parcel" "$work/"
cd "$work"

has_debug() {
    readelf -SW "$1" >sections
    grep -q '\.debug_info ' sections
}
"$compiler" build mvp.parcel -o app
if has_debug app; then exit 1; fi
"$compiler" build -g mvp.parcel -o app
has_debug app
readelf --debug-dump=decodedline app >lines
grep -E 'mvp.parcel +3 ' lines
readelf --debug-dump=info app >info
grep -E "DW_AT_name +: add$" info
grep -E "DW_AT_name +: y$" info
grep -F 'DW_OP_breg7' info
printf '35\n' | cmp - <(./app)
"$compiler" build mvp.parcel -o app
if has_debug app; then exit 1; fi

"$compiler" new demo
cd demo
cat >src/main.parcel <<'SOURCE'
@bake(std.io)
@bake(math)
declare main() { io.println(math.answer(34)) }
SOURCE
cat >src/math.parcel <<'SOURCE'
declare pub answer(x:int):int {
    return x + 1
}
SOURCE
"$compiler" build
has_debug target/dev/demo
sed -i '1i -- moved' src/math.parcel
"$compiler" build -v 2>stats
grep -E '^compiled 0( functions)?, reused [1-9]' stats
readelf --debug-dump=decodedline target/dev/demo >lines
grep -E 'math.parcel +3 ' lines
"$compiler" build --release
if has_debug target/release/demo; then exit 1; fi
sed -i '/^}/i\    profile.dev { debug = false }\n    profile.release { debug = true }' package.parcel
"$compiler" build
if has_debug target/dev/demo; then exit 1; fi
"$compiler" build --release
has_debug target/release/demo
"$compiler" build --debug --no-incremental
has_debug target/dev/demo
sed -i 's/debug = false/debug = 7/' package.parcel
if "$compiler" build >error 2>&1; then exit 1; fi
grep -qi debug error
