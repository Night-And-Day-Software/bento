@bake(std.process)
@bake(std.io)
@bake("../codegen/native.b")
@bake("../semantic/semantic.b")
@bake("../mir/mir.b")
@bake("../mir/ownership.b")
@bake(std.env)

declare required(key:string):string {
    match env.get(ref key) {
        case Some(value) { return value }
        case None { panic("set {key}") }
    }
}
declare main() {
    const source = required("KELDRO_SOURCE")
    const path = required("KELDRO_OBJECT")
    match semantic.check_file(ref source) {
        case Err(e) { io.println("{e.start} {e.end} {e.message}"); process.exit_with(1) }
        case Ok(m) {
            var graph = mir.lower(ref m)
            match ownership.verify(ref m, ref graph) {
                case Some(e) { io.println("{e.start} {e.end} {e.message}"); process.exit_with(1); return }
                case None {}
            }
            mir.cleanup(ref m, ref mut graph)
            match native.emit(ref m, ref graph, path) {
                case Err(e) { io.println(e); process.exit_with(1) }
                case Ok(_) {}
            }
        }
    }
}
