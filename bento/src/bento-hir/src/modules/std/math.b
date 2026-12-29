declare pub min<T>(a:T,b:T):T {
    if a < b { return a }
    return b
}
declare pub max<T>(a:T,b:T):T {
    if a > b { return a }
    return b
}
declare pub clamp<T>(x:T,low:T,high:T):T {
    if low > high { panic("invalid clamp bounds") }
    return min(max(x,low),high)
}
declare pub abs<T>(x:T):T {
    if x < 0 { return -x }
    return x
}
declare pub square<T>(x:T):T { return x * x }
declare pub sqrt(x:number):number {
    if x < 0 { panic("negative square root") }
    if x == 0 { return x }
    var scaled = x
    var factor = 1.0
    while scaled > 4 {
        if scaled / 4 == scaled { return x }
        scaled /= 4
        factor *= 2
    }
    while scaled < 1 {
        scaled *= 4
        factor /= 2
    }
    var root = scaled
    for i in 0..7 { root = (root + scaled / root) / 2 }
    return root * factor
}
