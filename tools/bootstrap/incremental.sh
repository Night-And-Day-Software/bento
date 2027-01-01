#!/usr/bin/env bash
set -euo pipefail
compiler=$(realpath "$1")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
if [[ -f std/runtime/host.c ]]; then
    export PARCEL_RUNTIME="$PWD/std/runtime/host.c" PARCEL_NET_RUNTIME="$PWD/std/runtime/net.c"
    export PARCEL_STDLIB="$PWD/std"
fi
PARCEL_CC="$(command -v cc)"
export PARCEL_CC
cd "$work"
"$compiler" new demo
cd demo
cat >src/main.parcel <<'SOURCE'
@bake(std.io)
@bake(math)
declare main() { io.println(math.answer()) }
SOURCE
change() {
    printf 'declare pub answer():int { return %s }\n' "$1" >src/math.parcel
}
change 35
"$compiler" build -v 2>stats
grep '^compiled ' stats
"$compiler" run --verbose >actual 2>stats
grep '^fresh ' stats
printf '35\n' | cmp - actual
change 36
"$compiler" build -v 2>stats
grep -E '^compiled [1-9][0-9]*, reused [1-9]' stats
printf '36\n' | cmp - <(target/dev/demo)
change missing
if "$compiler" build >error 2>&1; then exit 1; fi
grep -q missing error
change 36
printf damaged >target/dev/demo
"$compiler" build -v 2>stats
grep '^compiled ' stats
printf '36\n' | cmp - <(target/dev/demo)
# A failed relink must not mark the previous binary fresh.
change 37
printf '#!/usr/bin/env bash\nexit 1\n' >fail-cc
chmod +x fail-cc
if PARCEL_CC="$PWD/fail-cc" "$compiler" build >error 2>&1; then exit 1; fi
printf '36\n' | cmp - <(target/dev/demo)
change 36
"$compiler" build -v -L . -o external 2>stats
test ! -d .parcel-cache
printf '36\n' | cmp - <(./external)
"$compiler" build --release -v 2>stats
grep '^compiled ' stats
"$compiler" build -v --no-incremental -o uncached 2>stats
test ! -d .parcel-cache
printf '36\n' | cmp - <(./uncached)
"$compiler" clean
test ! -d target/dev/.parcel-cache
