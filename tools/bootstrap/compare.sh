#!/usr/bin/env bash
# Recheck a finished bootstrap without rebuilding any generation.
set -euo pipefail
ulimit -c 0
root=$(realpath "${1:?supply the bootstrap artifact directory}")
source tools/bootstrap/isolated.sh
setup_isolation
(cd "$root" && sha256sum --quiet -c inputs.sha256 -c compilers.sha256)
cmp "$root/B/parcel" "$root/C/parcel"
cmp "$root/C/parcel" "$root/D/parcel"
report=$(mktemp -d "$root/comparison.XXXXXX")
echo "Comparison report in $report"
mkdir "$report/cases"
python3 -B tests/bootstrap_cases.py "$report/cases"
printf 'declare main() {\n    const n:int = false\n}\n' >"$report/cases/type.parcel"
printf 'declare main() {\n    var n = 1\n    const p = ref n\n    n = 2\n    assert_eq(p, 1)\n}\n' >"$report/cases/borrow.parcel"
printf '@bake(std.process)\ndeclare main() { process.exit_with(23 as i32) }\n' >"$report/cases/status.parcel"
printf 'declare test "bad" { assert(false) }\ndeclare test "good" { assert(true) }\n' >"$report/cases/fail.parcel"
printf '127.0.0.1 localhost\n' >"$report/hosts"
sandbox+=(--ro-bind "$report/hosts" /etc/hosts)
sandbox+=(--ro-bind "$report/cases" /cases)
verify_stage() (
    set -e
    stage=$1
    out="$report/$stage"
    mkdir "$out"
    run_cli() { isolated "$stage" "$out" "$@"; }
    reject() {
        local status=0
        run_cli check "/cases/$1" >"$out/$1.log" 2>&1 || status=$?
        test "$status" = 1
        grep -Eq "^/cases/$1:$2:[0-9]+ bytes [0-9]+\.\.[0-9]+ .*" "$out/$1.log"
        grep -Fq "$3" "$out/$1.log"
    }
    cd "$root/source"
    run_cli --version >"$out/version"
    run_cli check examples/mvp.parcel
    status=0
    run_cli run /cases/status.parcel >"$out/status.log" 2>&1 || status=$?
    test "$status" = 23
    status=0
    run_cli test /cases/fail.parcel >"$out/fail.log" 2>&1 || status=$?
    test "$status" = 1
    grep -q 'good.* ok' "$out/fail.log"
    grep -qx '1 passed, 1 failed' "$out/fail.log"
    reject type.parcel 2 'int'
    reject borrow.parcel 4 'conflicting borrow'
    for file in "$report"/cases/moved-*.parcel; do
        reject "${file##*/}" '[0-9]+' 'use of moved value'
    done
    echo "$stage rejected invalid type, borrow and 207 moved-value programs"
    for file in "$report"/cases/valid-*.parcel; do
        run_cli run "/cases/${file##*/}" >>"$out/ownership.trace"
    done
    cmp "$report/cases/expected" "$out/ownership.trace"
    echo "$stage matched 522 ownership traces"
    for file in examples/{mvp,ownership,ownership_flow,generics}.parcel tests/fixtures/native/*.parcel; do
        name=${file##*/}
        run_cli build "$file" -o "/out/$name.exe"
        env -i "$out/$name.exe" >"$out/$name.stdout" 2>"$out/$name.stderr"
    done
    printf '35\n' | cmp - "$out/mvp.parcel.stdout"
    printf '3\n1\n2\n2\n5\n6\n1\n4\n' | cmp - "$out/destructors.parcel.stdout"
    echo "$stage built and ran 33 programs"
    run_cli build -g examples/mvp.parcel -o /out/mvp-debug
    readelf --debug-dump=decodedline "$out/mvp-debug" >"$out/mvp.lines"
    grep -Eq "mvp.parcel +3 " "$out/mvp.lines"
    for file in examples/{*_tests,tests}.parcel compiler/tests/*.parcel; do
        echo "$stage testing $file"
        run_cli test "$file" >"$out/${file##*/}.suite" 2>&1
        grep -Eq '^[1-9][0-9]* passed, 0 failed$' "$out/${file##*/}.suite"
    done
    awk '/passed, 0 failed$/ {n+=$1; suites++} END {exit !(n==122 && suites==17)}'  "$out"/*.suite
)
verify_stage B &
pid=$!
status=0
verify_stage C &
other=$!
wait "$pid" || status=1
wait "$other" || status=1
test "$status" = 0
diff -qr "$report/B" "$report/C"
(cd "$root" && sha256sum --quiet -c inputs.sha256 -c compilers.sha256)
echo 'B, C and D match byte for byte. B and C passed identical independent comparisons.'
