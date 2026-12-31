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

declare link(object:string, binary:string, flags:ref List<string>):Result<boolean,string> {
    const cc = setting("KELDRO_CC", "/usr/bin/cc")
    const runtime = setting("KELDRO_RUNTIME", "libraries/host.c")
    var args = List<string>.new()
    args.push(object)
    args.push(runtime)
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
    link(object.clone(), binary.clone(), ref flags)?
    return fs.move_file(ref binary, ref output)
}

pub declare build(source:ref string, output:ref string, flags:ref List<string>):Result<boolean,string> {
    if output == "" || path.extension(ref output) == "b" || fs.kind(ref output) == 2 { return Err("unsafe output path {output}") }
    if fs.exists(ref output) && fs.canonical(ref output) == fs.canonical(ref source) { return Err("output would overwrite source") }
    match semantic.check_file(ref source) {
        case Err(e) { return Err("{source}:{e.start} {e.end} {e.message}") }
        case Ok(m) {
            var graph = mir.lower(ref m)
            match ownership.verify(ref m, ref graph) {
                case Some(e) { return Err("{source}:{e.start} {e.end} {e.message}") }
                case None {}
            }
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
    }
}
