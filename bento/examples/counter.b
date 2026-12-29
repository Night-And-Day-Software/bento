@bake(std.io)
pub struct Counter {
    value:int = 0
    step:u8 = 1
}
impl Counter {

    declare pub new(start:int):Self {
        return Self { value: start }
    }
    declare pub increment(self:ref mut Self) {
        self.value += self.step as int
    }
    declare pub get(self:ref Self):int {
        return self.value
    }
}
declare main() {
    var counter = Counter.new(10)
    counter.increment()
    io.println(counter.get())
}
