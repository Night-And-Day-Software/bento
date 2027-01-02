#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
workspace=$PWD
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
export PARCEL_PREFIX="$tmp/my tools"
unset LD_LIBRARY_PATH PARCEL_RUNTIME PARCEL_STDLIB PARCEL_NET_RUNTIME PARCEL_CC
cd target/dist
sha256sum -c parcel-linux-x86_64.tar.gz.sha256
tar -C "$tmp" -xzf parcel-linux-x86_64.tar.gz
cd "$tmp"
installer=parcel-linux-x86_64/install.sh
mkdir -p "$PARCEL_PREFIX/bin"
touch "$PARCEL_PREFIX/bin/parcel"
if bash "$installer"; then exit 1; fi
rm "$PARCEL_PREFIX/bin/parcel"
bash "$installer"
bash "$installer"
export PATH="$PARCEL_PREFIX/bin:$PATH"
(cd "$PARCEL_PREFIX/lib/parcel/current/lib" && sha256sum -c SHA256SUMS)
grep -Fx "version=$(parcel --version)" "$PARCEL_PREFIX/lib/parcel/current/lib/BUILD"
grep -Fx "revision=$(cat "$PARCEL_PREFIX/lib/parcel/current/REVISION")" "$PARCEL_PREFIX/lib/parcel/current/lib/BUILD"
cp "$workspace/examples/mvp.parcel" .
bash "$workspace/tools/bootstrap/formatter.sh" "$(command -v parcel)"
bash "$workspace/tools/bootstrap/tooling.sh" "$(command -v parcel)"
parcel check mvp.parcel
bash "$workspace/tools/bootstrap/diagnostics.sh" "$(command -v parcel)"
bash "$workspace/tools/bootstrap/incremental.sh" "$(command -v parcel)"
bash "$workspace/tools/bootstrap/debug.sh" "$(command -v parcel)"
parcel run mvp.parcel >actual
printf '35\n' | cmp - actual
parcel build mvp.parcel -o demo
./demo | cmp - actual
parcel test "$workspace/examples/bytes_tests.parcel"
parcel new mathkit --lib
parcel new hello --entry app/start.parcel
cd hello
parcel add mathkit --path ../mathkit
cat >app/start.parcel <<'SOURCE'
@bake(pkg.mathkit)
@bake(std.io)
declare main() { io.println(mathkit.answer()) }
SOURCE
parcel run >actual
printf '42\n' | cmp - actual
parcel build --release
./target/release/hello >actual
printf '42\n' | cmp - actual
parcel remove mathkit
if parcel check; then exit 1; fi
parcel clean
cd ..
bash "$PARCEL_PREFIX/lib/parcel/current/install.sh" --uninstall
test ! -e "$PARCEL_PREFIX/bin/parcel"
