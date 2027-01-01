@bake(std.io)
declare type Pair { label:string; value:int }
declare type Set { first:Pair; last:int }
declare main() {
    var set = Set { last:7; first:Pair { label:"nested"; value:28 } }
    set.first.value += set.last
    io.println(set.first.value)
    const pair = set.first
    set.first = Pair { label:"other"; value:1 }
    io.println(pair.label)
    io.println(set.first.label)
    var rows = [(1, 2), (3, 4)]
    for i in 0..2 { rows[i].1 += 10; io.println(rows[i].1) }
}
