@bake("../linker/linker.b")
@bake(std.fs)
@bake(std.io)
@bake(std.path)
@bake(std.bytes)
@bake(std.process)

declare arguments():Result<List<string>,string> {
    const file = "/proc/self/cmdline"
    const data = fs.read_bytes(ref file)?
    var args = List<string>.new()
    var part = List<u8>.new()
    for i in 0..data.len() {
        const byte = data.get(i)
        if byte == 0 {
            args.push(bytes.to_utf8(ref part)?)
            part.clear()
        } else { part.push(byte) }
    }
    return Ok(args)
}

declare launch(binary:ref string):Result<int,string> {
    const args = List<string>.new()
    return process.run(ref binary, ref args)
}

declare temporary(command:ref string, source:ref string, flags:ref List<string>, binary:ref string):Result<int,string> {
    if command == "run" {
        linker.build(ref source, ref binary, ref flags)?
        return launch(ref binary)
    }
    const m = linker.checked(ref source)?
    const file = fs.canonical(ref source)
    var passed = 0
    var failed = 0
    for i in 0..m.nodes.len() {
        const node = m.nodes.borrow(i)
        if node.kind != "Test" || node.file != file { continue }
        var label = "at byte {node.start}"
        if node.children.len() > 1 {
            const title = m.nodes.borrow(node.children.get(0))
            label = title.text.clone()
        }
        if passed + failed == 0 { linker.compile(m.clone(), ref binary, ref flags, i)? }
        var selected = List<string>.new()
        selected.push("{i}")
        var success = false
        match process.run(ref binary, ref selected) {
            case Ok(code) { success = code == 0 }
            case Err(_) {}
        }
        if success { passed += 1; io.println("test {label} ... ok") }
        else { failed += 1; io.println("test {label} ... FAILED") }
    }
    io.println("{passed} passed, {failed} failed")
    if failed > 0 { return Ok(1) }
    return Ok(0)
}

declare cli():Result<int,string> {
    const args = arguments()?
    if args.len() < 2 || args.get(1) == "--help" || args.get(1) == "-h" {
        io.println("Usage: keldro <check|build|run|test> <source.b> [-o output] [-L directory] [-l library]")
        return Ok(0)
    }
    const command = args.get(1)
    if command == "--version" || command == "-V" { io.println("keldro 0.1.0"); return Ok(0) }
    if command != "check" && command != "build" && command != "run" && command != "test" { return Err("unknown command {command}") }
    if args.len() < 3 { return Err("missing source file") }
    const source = args.get(2)
    var output = ""
    var flags = List<string>.new()
    var i = 3
    while i < args.len() {
        const option = args.get(i)
        if i + 1 >= args.len() { return Err("missing argument for {option}") }
        const value = args.get(i + 1)
        if option == "-o" && command == "build" && output == "" { output = value }
        else {
            if option != "-L" && option != "-l" { return Err("unexpected option {option}") }
            flags.push("{option}{value}")
        }
        i += 2
    }
    if command == "check" { linker.checked(ref source)?; return Ok(0) }
    if command == "build" {
        if output == "" {
            const name = path.file_name(ref source)
            const data = bytes.from_utf8(ref name)
            if path.extension(ref name) != "b" { return Err("expected .b source") }
            var stem = List<u8>.new()
            for j in 0..data.len() - 2 { stem.push(data.get(j)) }
            output = bytes.to_utf8(ref stem)?
        }
        linker.build(ref source, ref output, ref flags)?
        return Ok(0)
    }
    const pid = process.id()
    const dir = ".keldro-{pid}"
    fs.create_dir(ref dir)?
    const binary = "{dir}/program"
    const outcome = temporary(ref command, ref source, ref flags, ref binary)
    if fs.exists(ref binary) { fs.remove_file(ref binary)? }
    fs.remove_dir(ref dir)?
    return outcome
}

declare main() {
    match cli() {
        case Ok(code) { if code != 0 { process.exit_with(code as i32) } }
        case Err(message) { io.println(message); process.exit_with(1) }
    }
}
