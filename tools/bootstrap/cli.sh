#!/usr/bin/env bash
# Build the Linux compiler once. Keep the old compiler and its bridge intact until smoke tests pass.
set -euo pipefail
cd "$(dirname "$0")/../.."
if [[ ${1:-} == --llvm ]]; then shift; exec bash tools/bootstrap/llvm.sh "$@"; fi
if [[ ${1:-} == --from-release ]]; then shift; exec bash tools/bootstrap/from-release.sh "$@"; fi
dest=target/bootstrap
mkdir -p "$dest"
work=$(mktemp -d "$dest/.build.XXXXXX")
trap 'rm -rf "$work"' EXIT
PARCEL_CC=$(command -v "${PARCEL_CC:-cc}")
export PARCEL_CC
unset PARCEL_STDLIB PARCEL_RUNTIME PARCEL_NET_RUNTIME LD_LIBRARY_PATH

case "${1:-}" in
    --from-rust) seed=target/debug/parcel ;;
    '') seed=${PARCEL_SEED:-$dest/parcel}
        if [[ ! -e $seed && -z ${PARCEL_SEED:-} ]]; then seed=target/debug/parcel; fi ;;
    *) echo "Usage: $0 [--from-rust|--from-release]" >&2; exit 2 ;;
esac

if [[ $seed == target/debug/parcel ]]; then
    cargo build --locked -p parcel -p parcel-clif --features parcel-clif/portable
    origin=rust
else
    cargo build --locked -p parcel-clif --features portable
    origin=${PARCEL_SEED_REVISION:-unknown}
    if [[ $seed == "$dest/parcel" && -f $dest/BUILD ]]; then
        origin=$(sed -n 's/^revision=//p' "$dest/BUILD")
        (cd "$dest" && sha256sum -c SHA256SUMS)
    fi
fi
cp target/debug/libparcel_clif.so "$work/"
seed_version=$("$seed" --version)
seed_hash=$(sha256sum "$seed" | cut -d' ' -f1)
echo "Building with $seed_version ($origin, $seed_hash)"
# Older seeds emit libc free for buffers consumed by take_utf8. Use the
# fallback allocator only in a temporary compiler, then rebuild normally.
if [[ $seed != target/debug/parcel ]]; then
    nm -D "$seed" >"$work/imports"
    if ! grep -q ' U kc_float_bits$' "$work/imports"; then
        printf '#define BT_LEGACY_SEED\n#include "%s/std/runtime/host.c"\n' "$PWD" >"$work/legacy.c"
        # Pre-heap seeds only deduplicate allocator declarations named malloc,
        # realloc and free. Adapt a private copy of the library for that pass.
        if ! grep -q " U kc_define_native$" "$work/imports"; then
            mkdir "$work/std"
            cp std/*.parcel "$work/std/"
            sed -i -E "s/bt_heap_(malloc|realloc|free)\\(/\\1(/g" "$work/std/"*.parcel
            export PARCEL_STDLIB="$work/std"
        fi
        PARCEL_RUNTIME="$work/legacy.c" "$seed" build compiler/cli/main.parcel \
            -L "$work" -l parcel_clif -o "$work/intermediate"
        patchelf --set-rpath '$ORIGIN' "$work/intermediate"
        seed="$work/intermediate"
        unset PARCEL_STDLIB
    fi
fi
"$seed" build compiler/cli/main.parcel -L "$work" -l parcel_clif -o "$work/parcel"
patchelf --set-rpath '$ORIGIN' "$work/parcel"
strip --strip-debug "$work/parcel" "$work/libparcel_clif.so"
"$work/parcel" run examples/mvp.parcel >"$work/actual"
printf '35\n' | cmp - "$work/actual"

revision=$(git rev-parse HEAD)
if [[ -n $(git status --porcelain -- compiler std bootstrap Cargo.toml Cargo.lock) ]]; then
    revision+=-dirty
fi
version=$("$work/parcel" --version)
cat >"$work/BUILD" <<META
version=$version
revision=$revision
seed_version=$seed_version
seed_revision=$origin
seed_sha256=$seed_hash
META
(cd "$work" && sha256sum parcel libparcel_clif.so BUILD > SHA256SUMS)
mv "$work"/{parcel,libparcel_clif.so,BUILD,SHA256SUMS} "$dest/"
cat "$dest/BUILD"
