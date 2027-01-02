#!/usr/bin/env bash
# Sourced by bootstrap.sh and compare.sh on Debian x86-64.
setup_isolation() {
    : "${root:?missing audit directory}"
    local file
    # Rust and Cargo live under /usr/local, outside these mounts.
    sandbox=(bwrap --unshare-pid --die-with-parent --dev /dev --proc /proc
        --tmpfs /tmp --dir /usr/bin --symlink usr/bin /bin
        --ro-bind /usr/include /usr/include --ro-bind /usr/lib /usr/lib
        --ro-bind /usr/lib64 /usr/lib64 --symlink usr/lib64 /lib64
        --symlink usr/lib /lib
        --dir /src --chdir /src --clearenv --setenv PATH /usr/bin
        --setenv PARCEL_CC /usr/bin/cc --setenv LD_LIBRARY_PATH /bridge
        --setenv TMPDIR /tmp --setenv LC_ALL C
        --ro-bind "$root/lib/libparcel_clif.so" /bridge/libparcel_clif.so)
    local -a tools=(/usr/bin/{cc,as,ld,bash,cat,sed,grep})
    for file in "${tools[@]}"; do
        sandbox+=(--ro-bind "$(realpath "$file")" "$file")
    done
    sandbox+=(--symlink bash /usr/bin/sh)
    toolchain_manifest() {
        dpkg-query -W | LC_ALL=C sort
        sha256sum "${tools[@]}"
    }
    if [[ -f "$root/toolchain.txt" ]]; then
        toolchain_manifest | cmp - "$root/toolchain.txt"
    else
        toolchain_manifest >"$root/toolchain.txt"
    fi
    for file in compiler std examples tests; do
        sandbox+=(--ro-bind "$root/source/$file" "/src/$file")
    done
}

isolated() {
    local compiler=$1 out=$2
    shift 2
    "${sandbox[@]}" --ro-bind "$root/$compiler/parcel" /compiler --bind "$out" /out \
        /bin/sh -ec '
            test ! -e /src/target
            test ! -e /src/bootstrap
            for cmd in parcel cargo rustc; do
                if command -v "$cmd"; then exit 99; fi
            done
            exec /compiler "$@"
        ' sh "$@"
}
