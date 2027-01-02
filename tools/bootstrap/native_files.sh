#!/usr/bin/env bash
# Exercise the shared filesystem ABI with either compiler.
set -euo pipefail
[[ $(uname -sm) == "Linux x86_64" ]] || exit 0
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/data"
# Force more than one getdents64 batch.
for i in {000..399}; do : >"$work/data/file-$i"; done
ln -s data/file-000 "$work/link"
ln -s loop "$work/loop"
ln -s missing "$work/broken"
cat >"$work/files.parcel" <<'SOURCE'
@bake(std.fs)
@bake(std.env)
@bake(std.result)
@bake(std.test.{assert, assert_eq})

declare main() {
    const name = "link"
    const cwd = result.unwrap_or(env.current_dir(), "")
    assert(cwd != "")
    const relative = "./data/../link"
    assert_eq(fs.canonical(ref relative), "{cwd}/data/file-000")
    const loop_name = "loop"
    const broken = "broken"
    assert_eq(fs.canonical(ref loop_name), "")
    assert_eq(fs.canonical(ref broken), "")
    const word = "café"
    assert_eq(result.unwrap_or(fs.write(ref name, ref word), -1), 5)
    assert_eq(result.unwrap_or(fs.append(ref name, ref word), -1), 5)
    assert_eq(result.unwrap_or(fs.read_to_string(ref name), ""), "cafécafé")
    assert(fs.is_symlink(ref name))
    assert_eq(fs.kind(ref name), 1)
    const dir = "data"
    assert_eq(fs.kind(ref dir), 2)
    const names = fs.entries(ref dir)
    assert(names.len() >= 400)
    assert_eq(names.get(names.len() - 400), "file-000")
    assert_eq(names.get(names.len() - 1), "file-399")
    const invalid = fs.read_to_string(ref dir)
    assert(result.is_err(ref invalid))
    const binary = fs.read_bytes(ref dir)
    assert(result.is_err(ref binary))
    const full = "/dev/full"
    if fs.exists(ref full) {
        const failed = fs.write(ref full, ref word)
        assert(result.is_err(ref failed))
    }
}
SOURCE
"$1" build "$work/files.parcel" -o "$work/files"
nm -u "$work/files" >"$work/imports"
if grep -E '[[:space:]](f(open|close|read|write|error)|open|read|write|close|opendir|readdir|closedir|rename|unlink|mkdir|rmdir|access|l?stat|realpath|getcwd|malloc|calloc|realloc|strdup|free)(@|$)' "$work/imports"; then
    echo 'unexpected host filesystem or allocator import' >&2
    exit 1
fi
# Opening the first file should still succeed if it gets descriptor zero.
(cd "$work" && ./files <&-)
printf 'cafécafé' | cmp - "$work/data/file-000"
