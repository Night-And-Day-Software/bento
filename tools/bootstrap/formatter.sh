#!/usr/bin/env bash
# Exercise the same formatter contract with either compiler.
set -euo pipefail
compiler=$(realpath "${1:?supply the compiler path}")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"
"$compiler" new demo --entry app/start.parcel
cd demo
rm parcel.lock
mkdir -p tests/nested
cat >original <<'SOURCE'
--[ Keep
  { this } ]--
declare main(){
var x=2*-3; x+=1
if x==1{
const s="hé {x+1}" -- }
}
}
SOURCE
cat >expected <<'SOURCE'
--[ Keep
  { this } ]--
declare main() {
    var x = 2 * -3; x += 1
    if x == 1 {
        const s = "hé {x+1}" -- }
    }
}
SOURCE
cp original app/start.parcel
printf 'declare test{\r\nassert(true)\r\n}' >tests/nested/sample.parcel
printf 'declare pub f(){}' >src/helper.parcel
printf 'ignored' >src/package.parcel
if "$compiler" fmt --check app/start.parcel >report 2>&1; then exit 1; fi
grep -q 'needs formatting' report
cmp original app/start.parcel
"$compiler" fmt app/start.parcel
cmp expected app/start.parcel
"$compiler" fmt app/start.parcel --check
if (cd tests && "$compiler" fmt --check) >report 2>&1; then exit 1; fi
grep -q 'sample.parcel' report
grep -q 'helper.parcel' report
test ! -e parcel.lock
cp original app/start.parcel
(cd tests && "$compiler" fmt)
cmp expected app/start.parcel
printf 'declare test {\n    assert(true)\n}\n' | cmp - tests/nested/sample.parcel
printf 'declare pub f() {}\n' | cmp - src/helper.parcel
printf 'ignored' | cmp - src/package.parcel
"$compiler" fmt --check
test ! -e parcel.lock
printf 'declare main( {' >broken.parcel
if "$compiler" fmt broken.parcel >report 2>&1; then exit 1; fi
printf 'declare main( {' | cmp - broken.parcel
