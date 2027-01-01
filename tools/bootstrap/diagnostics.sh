#!/usr/bin/env bash
set -euo pipefail
compiler=$(realpath "${1:?supply the self-hosted compiler}")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"

reject() {
    local status=0
    "$compiler" check main.parcel >report 2>&1 || status=$?
    test "$status" = 1
    for fragment in "$@"; do
        grep -Fq "$fragment" report || { cat report; exit 1; }
    done
}

printf 'declare main() { const s = "é"; const n:int = false }\r\n' >main.parcel
reject 'main.parcel:1:47 bytes 47..52 error[E0301]' 'expected int, found boolean' '^^^^^' 'help:'
printf 'declare main() {\n' >main.parcel
reject 'main.parcel:2:1 bytes 17..17' '2 |' '| ^'
printf '@bake(helper)\ndeclare main() { helper.get() }\n' >main.parcel
printf 'declare pub get():int {\n    return false\n}\n' >helper.parcel
reject 'helper.parcel:2:12' '2 |     return false' '|            ^^^^^'
printf 'declare main() {\n const s = "abc"\n const t = s\n const u = s\n}\n' >main.parcel
reject 'main.parcel:4:12' 'error[E0382]' 'main.parcel:3:12 value moved here' 'help:'
printf 'declare main() {\n var n = 1\n const p = ref n\n n = 2\n const y = p\n}\n' >main.parcel
reject 'main.parcel:4:2' 'error[E0502]' 'main.parcel:3:16 borrow begins here' 'help:'
