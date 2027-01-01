@bake(std.io)
struct Row { pub names:List<string> }
declare main() {
    var rows = List<Row>.new()
    for i in 0..3 {
        const names:List<string> = ["row {i}", "other"]
        rows.push(Row { names:names })
    }
    const saved = rows.clone()
    rows.clear()
    const row = saved.get(1)
    io.println(row.names.get(0))
    const second = row.clone()
    io.println(second.names.get(1))
}
