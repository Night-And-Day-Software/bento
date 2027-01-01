#!/usr/bin/env bash
# Build the checkout with a pinned Linux compiler and its matching Cranelift bridge.
set -euo pipefail
cd "$(dirname "$0")/../.."
if [[ $(uname -sm) != "Linux x86_64" ]]; then
    echo "The bootstrap binary requires x86-64 Linux." >&2
    exit 1
fi
tag=bootstrap-0.1.0
sha=2e4c45e3a2d0d7a442515057c84291f59595c84902b0d4941a377a7fc6ec8a23
name=parcel-linux-x86_64
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
if [[ -n ${PARCEL_BOOTSTRAP_ARCHIVE:-} ]]; then
    cp "$PARCEL_BOOTSTRAP_ARCHIVE" "$work/seed.tar.gz"
else
    curl -fsSL --retry 3 -o "$work/seed.tar.gz" \
        "https://github.com/Night-And-Day-Software/bento/releases/download/$tag/$name.tar.gz"
fi
(cd "$work" && printf '%s  seed.tar.gz\n' "$sha" | sha256sum -c -)
tar -xzf "$work/seed.tar.gz" -C "$work"
lib="$work/$name/lib"
PARCEL_CC="$(command -v "${PARCEL_CC:-cc}")"
export PARCEL_CC
unset PARCEL_STDLIB PARCEL_RUNTIME PARCEL_NET_RUNTIME
export LD_LIBRARY_PATH="$lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
"$lib/parcel" build compiler/cli/main.parcel -L "$lib" -l parcel_clif -o "$work/parcel"
cp "$lib/libparcel_clif.so" "$work/"
patchelf --add-rpath "\$ORIGIN" "$work/parcel"
unset LD_LIBRARY_PATH
"$work/parcel" run examples/mvp.parcel > "$work/actual"
printf '35\n' | cmp - "$work/actual"
mkdir -p target/bootstrap
mv "$work/libparcel_clif.so" target/bootstrap/
mv "$work/parcel" target/bootstrap/parcel
echo "Built target/bootstrap/parcel"
