#!/usr/bin/env bash
# Exercise each source as a root, including modules unused by the CLI.
set -euo pipefail
root=$(realpath "${1:?bootstrap directory}")
stage=${2:?compiler generation}
case "$stage" in A|B|C|D) ;; *) exit 2 ;; esac
source tools/bootstrap/isolated.sh
setup_isolation
(cd "$root" && sha256sum --quiet -c inputs.sha256 -c compilers.sha256)
out=$(mktemp -d "$root/tree-$stage.XXXXXX")
cd "$root/source"
for file in compiler/*/*.parcel; do
    echo "$stage checking $file"
    isolated "$stage" "$out" check "$file"
    echo "$file" >>"$out/checked"
done
echo "$stage checked $(wc -l <"$out/checked") sources"
