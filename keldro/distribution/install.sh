#!/usr/bin/env bash
set -euo pipefail
prefix=$(realpath -m "${KELDRO_PREFIX:-$HOME/.local}")
base="$prefix/lib/keldro"
link="$prefix/bin/keldro"
if [[ -L "$link" || -e "$link" ]]; then
    if [[ $(readlink "$link" || true) != "$base/current/bin/keldro" ]]; then
        echo "Refusing to replace unrelated $link" >&2
        exit 1
    fi
fi
case "${1:-}" in
    --uninstall)
        [[ -L "$link" && -f "$base/.installed" ]] || exit 1
        rm "$link"
        rm -rf -- "$base"
        echo 'Keldro removed.'
        exit ;;
    '') ;;
    *) echo 'Usage: bash install.sh [--uninstall]' >&2; exit 2 ;;
esac
[[ $(uname -sm) == 'Linux x86_64' ]] || { echo 'Requires x86-64 Linux.' >&2; exit 1; }
src=$(cd "$(dirname "$0")" && pwd)
if [[ -e "$base" && ! -f "$base/.installed" ]]; then
    echo "Refusing to overwrite $base" >&2
    exit 1
fi
mkdir -p "$prefix/bin" "$base"
touch "$base/.installed"
dest=$(mktemp -d "$base/build.XXXXXX")
trap 'rm -rf "$dest"' EXIT
cp -R "$src"/{bin,lib,share,LICENSE,REVISION,install.sh} "$dest/"
"$dest/bin/keldro" --version
old=$(readlink "$base/current" || true)
ln -s "$dest" "$dest.next"
mv -Tf "$dest.next" "$base/current"
trap - EXIT
if [[ ! -L "$link" ]]; then ln -s "$base/current/bin/keldro" "$link"; fi
if [[ "$old" == "$base"/build.?????? && "$old" != "$dest" ]]; then rm -rf -- "$old"; fi
echo "Installed $link"
case ":$PATH:" in
    *":$prefix/bin:"*) ;;
    *) printf 'Add this line to your shell profile and restart the shell:\nexport PATH=%q:$PATH\n' "$prefix/bin" ;;
esac
