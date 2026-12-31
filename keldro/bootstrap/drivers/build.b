@bake("../linker/linker.b")
@bake(std.io)
@bake(std.process)

declare main() {
    const source = linker.setting("KELDRO_SOURCE", "")
    const output = linker.setting("KELDRO_OUTPUT", "")
    const bridge = linker.setting("KELDRO_BRIDGE", "")
    var flags = List<string>.new()
    if bridge != "" {
        flags.push("-L{bridge}")
        flags.push("-lkeldro_clif")
    }
    match linker.build(ref source, ref output, ref flags) {
        case Ok(_) {}
        case Err(e) { io.println(e); process.exit_with(1) }
    }
}
