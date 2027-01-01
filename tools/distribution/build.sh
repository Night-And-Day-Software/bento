#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
out=$(mktemp -d "$PWD/target-dist.XXXXXX")
trap 'rm -rf "$out"' EXIT
name=parcel-linux-x86_64
dir="$out/$name"
mkdir -p "$dir"/{bin,lib,share} target/dist
bash tools/bootstrap/cli.sh "$@"
cp target/bootstrap/{parcel,libparcel_clif.so,BUILD,SHA256SUMS} "$dir/lib/"
cp -R std "$dir/share/"
cp LICENSE "$dir/"
install -m755 tools/distribution/parcel "$dir/bin/parcel"
install -m755 tools/distribution/install.sh "$dir/install.sh"
sed -n 's/^revision=//p' "$dir/lib/BUILD" >"$dir/REVISION"
tar -C "$out" -czf "target/dist/$name.tar.gz" "$name"
cd target/dist
sha256sum "$name.tar.gz" >"$name.tar.gz.sha256"
