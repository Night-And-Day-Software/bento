#!/usr/bin/env bash
# Package a single compiler with the native runtime and linker.
set -euo pipefail
cd "$(dirname "$0")/../.."
suffix=
case "$(uname -s)-$(uname -m)" in
    Linux-aarch64) host=linux-arm64 ;;
    Linux-x86_64) host=linux-x86_64-seed ;;
    Darwin-arm64) host=macos-arm64 ;;
    Darwin-x86_64) host=macos-x86_64 ;;
    MINGW*-x86_64|MSYS*-x86_64)
        host=windows-x86_64
        suffix=.exe
        unset CC
        rustc -vV | tr -d '\r' | grep -Fx 'host: x86_64-pc-windows-msvc'
        ;;
    *) echo "Unsupported native host" >&2; exit 1 ;;
esac
name=parcel-$host
PARCEL_STANDALONE=1 cargo build --locked --release -p parcel
mkdir -p target/dist
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
mkdir -p "$stage/$name/bin"
cp "target/release/parcel$suffix" "$stage/$name/bin/"
cp LICENSE "$stage/$name/"
git rev-parse HEAD > "$stage/$name/REVISION"
tar -C "$stage" -czf "target/dist/$name.tar.gz" "$name"
mkdir "$stage/test"
cp examples/{mvp,closure_tests,files_tests,net_tests}.parcel "$stage/test/"
tar -C "$stage/test" -xzf "target/dist/$name.tar.gz"
(
    cd "$stage/test"
    compiler="./$name/bin/parcel$suffix"
    # Run outside the checkout without development tools on the search path.
    unset CC CXX PARCEL_CC PARCEL_RUNTIME PARCEL_STDLIB PARCEL_NET_RUNTIME
    unset LIB LIBPATH INCLUDE SDKROOT DEVELOPER_DIR
    if [[ $host == windows-x86_64 ]]; then
        clean_path=$(cygpath -u "${SYSTEMROOT:?}/System32")
    else
        clean_path="$PWD/empty"
        mkdir "$clean_path"
    fi
    export PATH="$clean_path"
    "$compiler" --version
    output=$("$compiler" run mvp.parcel)
    test "${output%$'\r'}" = 35
    for suite in closure_tests files_tests net_tests; do
        "$compiler" test "$suite.parcel"
    done
)
cd target/dist
if command -v sha256sum >/dev/null; then
    sha256sum "$name.tar.gz" > "$name.tar.gz.sha256"
else
    shasum -a 256 "$name.tar.gz" > "$name.tar.gz.sha256"
fi
