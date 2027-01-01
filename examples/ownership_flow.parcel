@bake(std.io)

declare type Pair {
    left:string
    right:string
}

declare choose<@a>(first:ref @a string, second:ref @a string, useFirst:boolean):ref @a string {
    if useFirst { return first }
    return second
}

declare process(useFirst:boolean):string {
    var p = Pair { left: "left"; right: "right" }
    const selected = choose(ref p.left, ref p.right, useFirst)
    io.println(selected)
    const saved = p.left
    var answer:string
    if useFirst {
        answer = saved
    } else {
        answer = p.right
    }
    for i in 0..4 {
        const copy = answer.clone()
        if i == 0 { continue }
        if i == 2 { break }
        io.println(copy)
    }
    return answer
}

declare main() {
    io.println(process(true))
    io.println(process(false))
}
