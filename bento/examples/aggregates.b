@bake(std.io)

declare summarize(values:ref [int; 3]):(int, string) {
    var total = 0
    for i in 0..3 {
        total += values[i]
    }
    return (total, "total")
}

declare main() {
    var values = [10, 20, 30]
    values[1] += 2
    const summary = summarize(ref values)
    io.println(summary.1)
    io.println(summary.0)
}
