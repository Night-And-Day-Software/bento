#!/usr/bin/env bash
# The Rust seed embeds the standard library and C runtime sources.
set -euo pipefail
cd "$(dirname "$0")/../.."
suffix=
case "$(uname -s)-$(uname -m)" in
    Linux-aarch64) host=linux-arm64 ;;
    Linux-x86_64) host=linux-x86_64-seed ;;
    Darwin-arm64) host=macos-arm64 ;;
    Darwin-x86_64) host=macos-x86_64 ;;
    MINGW*-x86_64|MSYS*-x86_64) host=windows-x86_64; suffix=.exe; export CC="${CC:-gcc}" ;;
    *) echo "Unsupported native host" >&2; exit 1 ;;
esac
name=parcel-$host
cargo build --locked --release -p parcel
mkdir -p target/dist
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
mkdir -p "$stage/$name/bin"
cp "target/release/parcel$suffix" "$stage/$name/bin/"
cp LICENSE "$stage/$name/"
git rev-parse HEAD > "$stage/$name/REVISION"
tar -C "$stage" -czf "target/dist/$name.tar.gz" "$name"
mkdir "$stage/test"
cp examples/{mvp,closure_tests}.parcel "$stage/test/"
tar -C "$stage/test" -xzf "target/dist/$name.tar.gz"
(
    cd "$stage/test"
    compiler="./$name/bin/parcel$suffix"
    "$compiler" --version
    test "$("$compiler" run mvp.parcel | tr -d '\r')" = 35
    "$compiler" test closure_tests.parcel
)
cd target/dist
if command -v sha256sum >/dev/null; then
    sha256sum "$name.tar.gz" > "$name.tar.gz.sha256"
else
    shasum -a 256 "$name.tar.gz" > "$name.tar.gz.sha256"
fi
