@bake(std.io)
declare pub trait Printable {
    declare print(ref self)
}
struct Player {
    pub name:string
}
impl Printable for Player {
    declare print(ref self) {
        io.println(self.name)
    }
}
declare display<T:Printable>(value:ref T) {
    value.print()
}
declare identity<T>(value:T):T {
    return value
}
declare type Pair<A, B> {
    first:A
    second:B
}
declare enum Maybe<T> {
    Some(value:T)
    Empty
}
declare main() {
    const player = Player { name: "Ada" }
    display(ref player)
    const pair = Pair { first: identity(42); second: identity<string>("Keldro") }
    const item:Maybe<Pair<int, string>> = Maybe.Some(pair)
    match item {
        case Some(data) {
            io.println(data.first)
            io.println(data.second)
        }
        case Empty {}
    }
}
