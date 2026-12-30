@bake(std.io)
@bake(std.math as math)
@bake(std.test.{assert_eq})
@bake("tools")
@bake("message.b" as message)
@bake(local.tools.arithmetic.{add as plus})

declare main() {
    const total = plus(3, 4)
    assert_eq(total, 7)
    io.println(tools.arithmetic.add(2, 3))
    io.println(tools.double(total))
    io.println(math.sqrt(81))
    io.println(message.greeting())
}
