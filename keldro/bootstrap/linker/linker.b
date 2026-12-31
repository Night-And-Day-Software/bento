@bake(std.fs)
@bake(std.path)
@bake(std.env)
@bake(std.process)
@bake("../semantic/semantic.b")
@bake("../mir/mir.b")
@bake("../mir/ownership.b")
@bake("../codegen/native.b")

pub declare setting(key:string, fallback:string):string {
    match env.get(ref key) {
        case Some(value) { return value }
        case None { return fallback }
    }
}

declare link(object:string, binary:string, flags:ref List<string>, network:boolean):Result<boolean,string> {
    const cc = setting("KELDRO_CC", "/usr/bin/cc")
    const runtime = setting("KELDRO_RUNTIME", "libraries/host.c")
    var args = List<string>.new()
    args.push(object)
    args.push(runtime)
    if network { args.push(setting("KELDRO_NET_RUNTIME", "libraries/net.c")) }
    for j in 0..flags.len() { args.push(flags.get(j)) }
    args.push("-lm")
    args.push("-o")
    args.push(binary)
    const status = process.run(ref cc, ref args)?
    if status != 0 { return Err("linker {cc} exited with status {status}") }
    return Ok(true)
}

declare generate(m:ref semantic.Module, graph:ref List<mir.Op>, object:ref string, binary:ref string, output:ref string, flags:ref List<string>):Result<boolean,string> {
    native.emit(ref m, ref graph, object.clone())?
    var network = false
    for i in 0..m.nodes.len() {
        const node = m.nodes.borrow(i)
        if node.kind == "Foreign" && path.file_name(ref node.file) == "net.b" { network = true; break }
    }
    link(object.clone(), binary.clone(), ref flags, network)?
    return fs.move_file(ref binary, ref output)
}

pub declare build(source:ref string, output:ref string, flags:ref List<string>):Result<boolean,string> {
    if output == "" || path.extension(ref output) == "b" || fs.kind(ref output) == 2 { return Err("unsafe output path {output}") }
    if fs.exists(ref output) && fs.canonical(ref output) == fs.canonical(ref source) { return Err("output would overwrite source") }
    const m = checked(ref source)?
    return compile(m, ref output, ref flags, -1)
}

pub declare checked(source:ref string):Result<semantic.Module,string> {
    match semantic.check_file(ref source) {
        case Err(e) { return Err(location(ref source, e.start, e.end, e.message)) }
        case Ok(m) {
            const graph = mir.lower(ref m)
            match ownership.verify(ref m, ref graph) {
                case Some(e) { return Err(location(ref source, e.start, e.end, e.message)) }
                case None { return Ok(m) }
            }
        }
    }
}

declare location(source:ref string, start:int, end:int, message:string):string {
    var line = 1
    var column = 1
    match fs.read_bytes(ref source) {
        case Ok(data) {
            for i in 0..start {
                if i >= data.len() { break }
                const byte = data.get(i)
                if byte == 10 { line += 1; column = 1 }
                else { if (byte & 192) != 128 { column += 1 } }
            }
        }
        case Err(_) {}
    }
    return "{source}:{line}:{column} bytes {start}..{end} {message}"
}

pub declare compile(input:semantic.Module, output:ref string, flags:ref List<string>, selected:int):Result<boolean,string> {
    var m = input
    for i in 0..m.nodes.len() {
        const node = m.nodes.borrow_mut(i)
        if node.kind == "Test" {
            if selected >= 0 {
                node.kind = "Function"
                node.text = "$test"
                m.types.set(i, "void")
            } else { node.kind = "Template" }
        } else {
            if selected >= 0 && node.kind == "Function" && (node.text == "main" || node.text == "M0$main") { node.text = "original_main" }
        }
    }
    var graph = mir.lower(ref m)
    mir.cleanup(ref m, ref mut graph)
    const pid = process.id()
    const dir = "{output}.tmp-{pid}"
    fs.create_dir(ref dir)?
    const object = "{dir}/program.o"
    const binary = "{dir}/program"
    const outcome = generate(ref m, ref graph, ref object, ref binary, ref output, ref flags)
    if fs.exists(ref object) { fs.remove_file(ref object)? }
    if fs.exists(ref binary) { fs.remove_file(ref binary)? }
    fs.remove_dir(ref dir)?
    return outcome
}
