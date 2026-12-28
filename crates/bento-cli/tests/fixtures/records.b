@bake(std.io)
declare type Pair { a:string; b:string }
declare type Parcel { contents:Pair; number:int }
declare make(a:string, b:string):Pair {
    return Pair { a:a; b:b }
}
declare wrap(p:Pair):Parcel {
    return Parcel { contents:p; number:7 }
}
declare swap(p:Pair):Pair {
    return Pair { a:p.b; b:p.a }
}
declare edit(a:ref mut string,b:ref mut string) {
    a = "new"
    b = "other"
}
declare main() {
    var p = wrap(swap(make("first","second")))
    const left = p.contents.a
    io.println(p.contents.b)
    p.contents.a = left
    const q = p.clone()
    edit(ref mut p.contents.a,ref mut p.contents.b)
    io.println(p.contents.a)
    io.println(q.contents.a)
    const old = p.contents
    io.println(p.number)
    p.contents = swap(old)
    io.println(p.contents.a)
    wrap(make("unused","discarded"))
}
