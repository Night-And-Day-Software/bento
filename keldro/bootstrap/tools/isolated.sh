# Sourced by bootstrap.sh and compare.sh. Only Nix's native tool closure,
# one compiler executable, the bridge, sources and one output are mounted.
setup_isolation() {
    local tool file store
    local -a roots=()
    local path=
    for tool in cc bash cat sed grep; do
        file=$(command -v "$tool")
        roots+=("$(dirname "$(dirname "$file")")")
        path="${path:+$path:}$(dirname "$file")"
    done
    sandbox=(bwrap --unshare-pid --die-with-parent --dev /dev --proc /proc
        --tmpfs /tmp --dir /bin --symlink "$(command -v bash)" /bin/sh
        --dir /src --chdir /src --clearenv --setenv PATH "$path"
        --setenv KELDRO_CC "$(command -v cc)" --setenv LD_LIBRARY_PATH /lib
        --setenv TMPDIR /tmp --setenv LC_ALL C
        --ro-bind "$root/lib/libkeldro_clif.so" /lib/libkeldro_clif.so)
    if [[ -f "$root/toolchain.txt" ]]; then
        nix-store -qR "${roots[@]}" | LC_ALL=C sort -u | cmp - "$root/toolchain.txt"
    else
        nix-store -qR "${roots[@]}" | LC_ALL=C sort -u >"$root/toolchain.txt"
    fi
    while read -r store; do
        sandbox+=(--ro-bind "$store" "$store")
    done <"$root/toolchain.txt"
    for file in bootstrap libraries examples tests; do
        sandbox+=(--ro-bind "$root/source/$file" "/src/$file")
    done
}

isolated() {
    local compiler=$1 out=$2
    shift 2
    "${sandbox[@]}" --ro-bind "$root/$compiler/keldro" /compiler --bind "$out" /out \
        /bin/sh -ec '
            test ! -e /src/target
            test ! -e /src/src
            for cmd in keldro cargo rustc; do
                if command -v "$cmd"; then exit 99; fi
            done
            exec /compiler "$@"
        ' sh "$@"
}
