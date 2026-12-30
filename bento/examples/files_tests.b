@bake(std.path)
@bake(std.fs)
@bake(std.result as results)

declare test "joining paths keeps inputs available" {
    const root = "/tmp/"
    const child = "café"
    const empty = ""
    assert_eq(path.join(ref root, ref child), "/tmp/café")
    assert_eq(path.join(ref child, ref root), "/tmp/")
    assert_eq(path.join(ref empty, ref child), "café")
    assert_eq(path.join(ref child, ref empty), "café")
    assert(path.is_absolute(ref root))
    assert(!path.is_absolute(ref empty))
    assert_eq(path.join(ref child, ref child), "café/café")
}

declare test "components respect roots, dotfiles and trailing slashes" {
    const name = "/文//a.tar.gz/"
    const root = "/"
    const hidden = ".config"
    const empty = ""
    assert_eq(path.parent(ref name), "/文")
    assert_eq(path.file_name(ref name), "a.tar.gz")
    assert_eq(path.extension(ref name), "gz")
    assert_eq(path.extension(ref hidden), "")
    assert_eq(path.parent(ref hidden), "")
    assert_eq(path.parent(ref root), "/")
    assert_eq(path.file_name(ref root), "")
    assert_eq(path.file_name(ref empty), "")
}

declare test "missing paths return errors" {
    const missing = ""
    assert(!fs.exists(ref missing))
    const read = fs.read_to_string(ref missing)
    assert(results.is_err(ref read))
    const written = fs.write(ref missing, ref missing)
    assert(results.is_err(ref written))
}
