@bake(std.io)
@bake(std.fmt)

declare main() {
    const name = "Keldro"
    const count = 7
    const price = 3.5
    io.println("Hello, {name}! {{total}} = {count as number * price:.2}")
    io.println(fmt.format("{} costs {:.2} per item", name, price))
    io.println("Hex {count:02X}, binary {count:b}, ready {true}")
    io.println(fmt.to_string(count))
}
