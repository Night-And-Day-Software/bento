#!/usr/bin/env bash
# Select the LLVM implementation of the compiler's backend module at build time.
# Only Parcel sources are staged. A previous LLVM compiler needs no Rust tools.
set -euo pipefail
cd "$(dirname "$0")/../.."
[[ $(uname -sm) == "Linux x86_64" ]] || { echo 'LLVM currently targets x86-64 Linux' >&2; exit 1; }
if [[ ${1:-} == --from-release ]]; then exec bash tools/bootstrap/from-release.sh --llvm; fi
dest=target/llvm
mkdir -p "$dest"
work=$(mktemp -d "$dest/.build.XXXXXX")
trap 'rm -rf "$work"' EXIT
PARCEL_CC=$(command -v "${PARCEL_CC:-cc}")
export PARCEL_CC
unset PARCEL_STDLIB PARCEL_RUNTIME PARCEL_NET_RUNTIME LD_LIBRARY_PATH
lib=${PARCEL_LLVM_LIB:-}
if [[ -z $lib ]]; then lib=$(llvm-config --libdir); fi
lib=$(realpath "$lib")
test -f "$lib/libLLVM.so" || { echo "Missing $lib/libLLVM.so" >&2; exit 1; }
case "${1:-}" in
    --legacy-stage) seed=${PARCEL_SEED:?}; dest=${2:?}
        export PARCEL_RUNTIME="$dest/legacy.c" PARCEL_STDLIB="$dest/std" ;;
    --from-rust) seed=target/debug/parcel ;;
    '') seed=${PARCEL_SEED:-$dest/parcel}
        if [[ ! -x $seed && -z ${PARCEL_SEED:-} ]]; then seed=target/debug/parcel; fi ;;
    *) echo 'Usage: bash tools/bootstrap/cli.sh --llvm [--from-rust|--from-release]' >&2; exit 2 ;;
esac
if [[ $seed == target/debug/parcel ]]; then
    cargo build --locked -p parcel
elif [[ $seed == "$dest/parcel" ]]; then
    (cd "$dest" && sha256sum -c SHA256SUMS)
fi
# Do not modify the checkout or include the Rust bridge in the source snapshot.
cp --parents compiler/{cli,codegen,linker,mir,project,semantic,syntax}/*.parcel "$work/"
mkdir -p "$work/compiler/backend"
cp compiler/llvm/llvm.parcel "$work/compiler/backend/clif.parcel"
# Link the cache into the compiler only. Generated programs never depend on it.
include=${PARCEL_LLVM_INCLUDE:-}
if [[ -z $include ]]; then include=$(llvm-config --includedir); fi
"${CXX:-c++}" -std=c++17 -O2 -fPIC -isystem "$include" -c compiler/llvm/cache.cpp -o "$work/cache.o"
ar rcs "$work/libparcel_cache.a" "$work/cache.o"
echo "Building the LLVM compiler with $seed"
"$seed" build "$work/compiler/cli/main.parcel" -L "$work" -l parcel_cache -L "$lib" -l LLVM -l stdc++ -o "$work/parcel"
cxxlib=$(dirname "$(realpath "$("${CXX:-c++}" -print-file-name=libstdc++.so)")")
patchelf --set-rpath "$lib:$cxxlib" "$work/parcel"
readelf -d "$work/parcel" >"$work/dynamic"
grep -q 'NEEDED.*libLLVM' "$work/dynamic"
if grep -q 'parcel_clif' "$work/dynamic"; then exit 1; fi
unset PARCEL_RUNTIME PARCEL_STDLIB
"$work/parcel" run examples/mvp.parcel >"$work/output"
printf '35\n' | cmp - "$work/output"
{
    echo "revision=$(git rev-parse HEAD)"
    echo "backend=llvm"
    echo "library=$(realpath "$lib/libLLVM.so")"
    echo "seed_sha256=$(sha256sum "$seed" | cut -d' ' -f1)"
} >"$work/BUILD"
(cd "$work" && sha256sum parcel BUILD >SHA256SUMS)
mv "$work"/{parcel,BUILD,SHA256SUMS} "$dest/"
cat "$dest/BUILD"
