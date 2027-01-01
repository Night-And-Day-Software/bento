@bake(std.io)
declare main() {
    const seed = 10
    var add = (x:int):int => {
        seed += x
        return seed
    }
    io.println(add(2))
    io.println(add(3))
    io.println(seed)
    var total = 0
    const step = 2
    var tick = [ref mut total, ref step] ():int => {
        total += step
        return total
    }
    io.println(tick())
    io.println(tick())
    io.println(total)
    var values:List<int> = [1]
    var append = (x:int):int => {
        values.push(x)
        return values.len()
    }
    io.println(append(42))
    io.println(append(43))
}
