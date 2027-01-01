@bake(std.io)
declare enum Direction {
    North
    South
    East
    West
}
declare enum Shape {
    Circle(radius:number)
    Rectangle(width:number, height:number)
}
declare area(shape:Shape):number {
    match shape {
        case Circle(r) { return 3.141592653589793 * r * r }
        case Rectangle(w, h) { return w * h }
    }
}
declare main() {
    const heading = Direction.North
    match heading {
        case North { io.println("north") }
        case _ { io.println("other") }
    }
    io.println(area(Shape.Rectangle(3, 4)))
    io.println(area(Circle(1)))
}
