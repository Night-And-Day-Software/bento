@bake(std.io)
declare class Item {
    pub name:string
    declare drop(self:ref mut Self) { io.println(self.name) }
}
declare class Group {
    pub item:Item
    declare drop(self:ref mut Self) { io.println("group") }
}
declare make():Item {
    const local = Item { name:"local" }
    if true { return Item { name:"result" } }
    return local
}
declare main() {
    var unused:Item
    var first = Item { name:"first" }
    const moved = first
    first = Item { name:"second" }
    first = Item { name:"third" }
    { const nested = Group { item:Item { name:"nested" } } }
    make()
    for i in 0..3 {
        const each = Item { name:"loop" }
        if i == 0 { continue }
        break
    }
}
