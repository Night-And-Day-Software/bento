@bake(std.io)
declare class Owner {
    pub id:int
    declare drop(ref mut self) { io.println(self.id) }
}
declare type Pair { a:Owner; b:Owner }
declare trace(stop:boolean) {
    var x = Owner { id:1 }
    const y = x
    x = Owner { id:2 }
    if stop {
        const z = Owner { id:3 }
        return
    }
    x = Owner { id:4 }
    const p = Pair { a:Owner { id:5 }; b:Owner { id:6 } }
    const part = p.a
}
declare main() {
    trace(true)
    trace(false)
}
