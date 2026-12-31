#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
workspace=$PWD
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
export KELDRO_PREFIX="$tmp/my tools"
unset LD_LIBRARY_PATH KELDRO_RUNTIME KELDRO_STDLIB KELDRO_NET_RUNTIME KELDRO_CC
cd target/dist
sha256sum -c keldro-linux-x86_64.tar.gz.sha256
tar -C "$tmp" -xzf keldro-linux-x86_64.tar.gz
cd "$tmp"
installer=keldro-linux-x86_64/install.sh
mkdir -p "$KELDRO_PREFIX/bin"
touch "$KELDRO_PREFIX/bin/keldro"
if bash "$installer"; then exit 1; fi
rm "$KELDRO_PREFIX/bin/keldro"
bash "$installer"
bash "$installer"
export PATH="$KELDRO_PREFIX/bin:$PATH"
cp "$workspace/examples/mvp.b" .
keldro check mvp.b
keldro run mvp.b >actual
printf '35\n' | cmp - actual
keldro build mvp.b -o demo
./demo | cmp - actual
keldro test "$workspace/examples/bytes_tests.b"
bash "$KELDRO_PREFIX/lib/keldro/current/install.sh" --uninstall
test ! -e "$KELDRO_PREFIX/bin/keldro"
