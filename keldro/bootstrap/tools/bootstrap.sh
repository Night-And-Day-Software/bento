#!/usr/bin/env bash
# From keldro/ in nix develop ./nix. Refuse to reuse an existing directory.
set -euo pipefail
ulimit -c 0
root=$(realpath -m "${1:?supply a fresh output directory}")
mkdir "$root"
echo "Bootstrap artifacts in $root"
mkdir "$root"/{source,lib,A}
cp --parents bootstrap/*/*.b libraries/{host.c,net.c} libraries/std/*.b \
    examples/{*_tests,tests,mvp,ownership,ownership_flow,generics}.b \
    tests/fixtures/native/*.b "$root/source"
cargo build --locked -p keldro -p keldro-clif
cp target/debug/libkeldro_clif.so "$root/lib/"
git rev-parse HEAD >"$root/revision"
sha256sum target/debug/keldro >"$root/seed.sha256"
(
    cd "$root"
    find source lib -type f -print0 | LC_ALL=C sort -z | xargs -0 sha256sum >inputs.sha256
)
entry=bootstrap/cli/main.b
echo "Rust -> A"
(cd "$root/source" && "$OLDPWD/target/debug/keldro" build "$entry" -L "$root/lib" -l keldro_clif -o "$root/A/keldro")
source bootstrap/tools/isolated.sh
setup_isolation
(cd "$root" && sha256sum A/keldro) | tee "$root/compilers.sha256"
previous=A
for stage in B C D; do
    echo "$previous -> $stage"
    mkdir "$root/$stage"
    (cd "$root" && sha256sum --quiet -c inputs.sha256 -c compilers.sha256)
    isolated "$previous" "$root/$stage" build "$entry" -L /lib -l keldro_clif -o /out/keldro
    test -x "$root/$stage/keldro"
    (cd "$root" && sha256sum "$stage/keldro") | tee -a "$root/compilers.sha256"
    previous=$stage
done
cmp "$root/B/keldro" "$root/C/keldro"
cmp "$root/C/keldro" "$root/D/keldro"
bash bootstrap/tools/compare.sh "$root"
bash bootstrap/tools/package.sh generations "$root"
