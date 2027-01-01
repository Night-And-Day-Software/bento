#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
out=$(mktemp -d "$PWD/target-dist.XXXXXX")
trap 'rm -rf "$out"' EXIT
name=parcel-linux-x86_64
dir="$out/$name"
mkdir -p "$dir"/{bin,lib,share} target/dist
if [[ ${1:-} == --from-release ]]; then
    bash tools/bootstrap/from-release.sh
    cp target/bootstrap/{parcel,libparcel_clif.so} "$dir/lib/"
else
    cargo build --locked -p parcel -p parcel-clif --features parcel-clif/portable
    cp target/debug/libparcel_clif.so "$dir/lib/"
    entry=compiler/cli/main.parcel
    target/debug/parcel build "$entry" -L "$dir/lib" -l parcel_clif -o "$out/seed"
    PARCEL_CC="$(command -v cc)"
    export PARCEL_CC
    LD_LIBRARY_PATH="$dir/lib" "$out/seed" build "$entry" -L "$dir/lib" -l parcel_clif -o "$dir/lib/parcel"
fi
patchelf --set-rpath "\$ORIGIN" "$dir/lib/parcel"
strip --strip-debug "$dir/lib/"*
cp -R std "$dir/share/"
cp LICENSE "$dir/"
install -m755 tools/distribution/parcel "$dir/bin/parcel"
install -m755 tools/distribution/install.sh "$dir/install.sh"
git rev-parse HEAD >"$dir/REVISION"
tar -C "$out" -czf "target/dist/$name.tar.gz" "$name"
cd target/dist
sha256sum "$name.tar.gz" >"$name.tar.gz.sha256"
