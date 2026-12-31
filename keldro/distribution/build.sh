#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
out=$(mktemp -d "$PWD/target-dist.XXXXXX")
trap 'rm -rf "$out"' EXIT
name=keldro-linux-x86_64
dir="$out/$name"
mkdir -p "$dir"/{bin,lib,share} target/dist
cargo build --locked -p keldro -p keldro-clif --features keldro-clif/portable
cp target/debug/libkeldro_clif.so "$dir/lib/"
entry=bootstrap/cli/main.b
target/debug/keldro build "$entry" -L "$dir/lib" -l keldro_clif -o "$out/seed"
export KELDRO_CC="$(command -v cc)"
LD_LIBRARY_PATH="$dir/lib" "$out/seed" build "$entry" -L "$dir/lib" -l keldro_clif -o "$dir/lib/keldro"
patchelf --set-rpath '$ORIGIN' "$dir/lib/keldro"
strip --strip-debug "$dir/lib/"*
cp -R libraries "$dir/share/"
cp ../LICENSE "$dir/"
install -m755 distribution/keldro "$dir/bin/keldro"
install -m755 distribution/install.sh "$dir/install.sh"
git rev-parse HEAD >"$dir/REVISION"
tar -C "$out" -czf "target/dist/$name.tar.gz" "$name"
cd target/dist
sha256sum "$name.tar.gz" >"$name.tar.gz.sha256"
