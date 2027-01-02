#!/usr/bin/env bash
set -euo pipefail
compiler=$(realpath "${1:?pass compiler}")
if [[ -f std/runtime/host.c ]]; then
    export PARCEL_STDLIB="$PWD/std" PARCEL_RUNTIME="$PWD/std/runtime/host.c"
fi
PARCEL_CC=$(command -v cc)
export PARCEL_CC
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

reject() {
    if "$compiler" "$@" >"$work/error" 2>&1; then
        echo "unexpected success: $*" >&2
        exit 1
    fi
    test -s "$work/error"
}

examples=$(realpath "$(dirname "$0")/../../examples")
"$compiler" doc "$examples/counter.parcel" -o "$work/api.htm"
grep -q '<h2>Counter.increment</h2>' "$work/api.htm"
reject doc "$examples/counter.parcel" -o "$work/api.txt"
reject emit "$examples/mvp.parcel" --kind invalid
reject bench "$examples/mvp.parcel" --iterations 0
reject bench "$examples/mvp.parcel" --iterations 4294967296
reject bench "$examples/mvp.parcel" --iterations -1

cd "$work"
"$compiler" new sample
cd sample
cat >src/main.parcel <<'SOURCE'
@bake(std.io)
--- Compare <tags> & text
--- in a second line.
declare pub answer():int { return 35 }
declare hidden():int { return 42 }
declare main() { io.println(answer()) }
SOURCE
"$compiler" doc
grep -q 'Compare &lt;tags&gt; &amp; text in a second line.' src/main.html
if grep -Eq 'hidden|return 35' src/main.html; then exit 1; fi
"$compiler" emit --kind ast >ast
grep -q Program ast
"$compiler" emit --kind hir >hir
grep -q 'Function.*answer.*type=int' hir
"$compiler" emit >mir
grep -q 'site=.*root=.*next=' mir
"$compiler" emit --kind clif >clif
grep -q 'block0' clif
test ! -e target/dev/sample
"$compiler" bench --release --iterations 2 >bench
grep -Ex '2 runs, mean [0-9]+\.[0-9]{3} ms, min [0-9]+\.[0-9]{3} ms' bench
test "$(wc -l <bench)" = 1
printf '@bake(std.process)\ndeclare main() { process.exit_with(7) }\n' >src/main.parcel
reject bench --iterations 2
grep -q 'iteration 1.*7' "$work/error"
printf 'declare main() { const n:int = false }\n' >src/main.parcel
"$compiler" emit --kind ast >ast
reject emit --kind hir
reject emit --kind mir
echo "CLI tooling passed"
