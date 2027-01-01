#!/usr/bin/env bash
# Linux distribution step. Keep raw compiler outputs for independent auditing.
set -euo pipefail
package_compiler() (
    binary=$1
    directory=$2
    temporary=$(mktemp "$binary.XXXXXX")
    trap 'rm -f "$temporary"' EXIT
    cp "$binary" "$temporary"
    chmod 755 "$temporary"
    patchelf --add-rpath "$directory" "$temporary"
    env -i "$temporary" --version | grep -qx 'parcel 0.1.0'
    mv "$temporary" "$binary"
)
case "$1" in
    cli)
        package_compiler target/bootstrap/parcel '$ORIGIN/../debug'
        ;;
    generations)
        cd "$2"
        sha256sum --quiet -c inputs.sha256 -c compilers.sha256
        mkdir raw
        cp compilers.sha256 raw/
        for stage in A B C D; do
            mkdir "raw/$stage"
            cp "$stage/parcel" "raw/$stage/"
        done
        (cd raw && sha256sum --quiet -c compilers.sha256)
        for stage in A B C D; do
            package_compiler "$stage/parcel" '$ORIGIN/../lib'
        done
        cmp B/parcel C/parcel
        cmp C/parcel D/parcel
        sha256sum {A,B,C,D}/parcel >compilers.sha256
        ;;
    *) exit 2 ;;
esac
