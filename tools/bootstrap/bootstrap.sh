#!/usr/bin/env bash
# From the repository root in the Docker development shell. Refuse to reuse an existing directory.
set -euo pipefail
ulimit -c 0
root=$(realpath -m "${1:?supply a fresh output directory}")
mkdir "$root"
echo "Bootstrap artifacts in $root"
mkdir "$root"/{source,lib,A}
cp --parents compiler/*/*.parcel std/runtime/{host.c,heap.c,net.c,start.S} std/*.parcel \
    examples/{*_tests,tests,mvp,ownership,ownership_flow,generics}.parcel \
    tests/fixtures/native/*.parcel "$root/source"
cargo build --locked -p parcel -p parcel-clif
cp target/debug/libparcel_clif.so "$root/lib/"
git rev-parse HEAD >"$root/revision"
sha256sum target/debug/parcel >"$root/seed.sha256"
(
    cd "$root"
    find source lib -type f -print0 | LC_ALL=C sort -z | xargs -0 sha256sum >inputs.sha256
)
entry=compiler/cli/main.parcel
echo "Rust -> A"
(cd "$root/source" && "$OLDPWD/target/debug/parcel" build "$entry" -L "$root/lib" -l parcel_clif -o "$root/A/parcel")
source tools/bootstrap/isolated.sh
setup_isolation
(cd "$root" && sha256sum A/parcel) | tee "$root/compilers.sha256"
previous=A
for stage in B C D; do
    echo "$previous -> $stage"
    mkdir "$root/$stage"
    (cd "$root" && sha256sum --quiet -c inputs.sha256 -c compilers.sha256)
    isolated "$previous" "$root/$stage" build "$entry" -L /bridge -l parcel_clif -o /out/parcel
    test -x "$root/$stage/parcel"
    (cd "$root" && sha256sum "$stage/parcel") | tee -a "$root/compilers.sha256"
    previous=$stage
done
cmp "$root/B/parcel" "$root/C/parcel"
cmp "$root/C/parcel" "$root/D/parcel"
bash tools/bootstrap/compare.sh "$root"
bash tools/bootstrap/package.sh generations "$root"
