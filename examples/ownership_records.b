@bake(std.io)
declare type Entry<@a> { key:ref @a string; value:string }
declare type Pair<@a,@b> { left:Entry<@a>; right:ref @b string }
declare make<@a,@b>(key:ref @a string, other:ref @b string):Pair<@a,@b> {
    return Pair { left:Entry { key:ref key; value:"owned" }; right:ref other }
}
declare forward<@a,@b>(pair:Pair<@a,@b>):Pair<@a,@b> { return pair }
declare main() {
    const key = "key"
    var other = "other"
    const pair = forward(make(ref key,ref other))
    io.println(pair.right)
    other = "changed"
    const value = pair.left.value
    io.println(pair.left.key)
    io.println(value)
    make(ref key,ref other)
}
