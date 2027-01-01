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
# Missing local candidates are dependencies even when bundled math wins.
rm src/math.parcel
sed -i 's/math.answer()/math.min(12, 13)/' src/main.parcel
"$compiler" build
printf '12\n' | cmp - <(target/dev/demo)
printf 'declare pub min(a:int,b:int):int { return b }\n' >src/first.parcel
ln -s first.parcel src/math.parcel
"$compiler" build
printf '13\n' | cmp - <(target/dev/demo)
printf 'declare pub min(a:int,b:int):int { return 14 }\n' >src/second.parcel
ln -sfn second.parcel src/math.parcel
"$compiler" build
printf '14\n' | cmp - <(target/dev/demo)
mkdir src/math
if "$compiler" build >error 2>&1; then exit 1; fi
grep -q ambiguous error
rm src/math.parcel
mv src/second.parcel src/math/second.parcel
"$compiler" build
"$compiler" build -v 2>stats
grep '^fresh ' stats
printf 'invalid source\n' >src/math/extra.parcel
if "$compiler" build >error 2>&1; then exit 1; fi
grep -q extra.parcel error
rm src/math/extra.parcel
# Corrupt dependency metadata must trigger a full reload.
for stamp in target/dev/.parcel-cache/*.stamp; do printf broken >"$stamp"; done
"$compiler" build -v 2>stats
grep '^compiled ' stats
printf '14\n' | cmp - <(target/dev/demo)
# Changing only a dependency entry leaves the previous file intact.
(cd .. && "$compiler" new mathkit --lib)
"$compiler" add mathkit --path ../mathkit
printf '@bake(pkg.mathkit)\n@bake(std.io)\ndeclare main() { io.println(mathkit.answer()) }\n' >src/main.parcel
"$compiler" build
printf '42\n' | cmp - <(target/dev/demo)
printf 'declare pub answer():int { return 43 }\n' >../mathkit/src/other.parcel
sed -i 's/lib\.parcel/other.parcel/' ../mathkit/package.parcel
"$compiler" build
printf '43\n' | cmp - <(target/dev/demo)
"$compiler" clean
test ! -d target/dev/.parcel-cache
