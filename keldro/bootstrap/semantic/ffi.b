@bake(container)
@bake(std.bytes)

-- Keep permissions on the address type, independent of binding mutability.
pub declare pointer(ty:string):boolean {
    const family = container.family(ty)
    return family == "$ptrmut" || family == "$ptrconst"
}

pub declare scalar(ty:string):boolean {
    return ty == "i8" || ty == "u8" || ty == "i16" || ty == "u16" || ty == "i32" || ty == "u32" || ty == "int" || ty == "u64" || ty == "isize" || ty == "usize" || ty == "f32" || ty == "number" || pointer(ty)
}

pub declare element(ty:string):string {
    const part = container.slot(ty, 1)
    return part.0
}

pub declare display(ty:string):string {
    if ty == "$ptrconst<u8>" { return "cstr" }
    if !pointer(ty.clone()) { return ty }
    const inner = display(element(ty.clone()))
    if container.family(ty) == "$ptrmut" { return "ptr<mut {inner}>" }
    return "ptr<const {inner}>"
}

pub declare symbol(name:ref string):boolean {
    if name == "main" { return false }
    const data = bytes.from_utf8(ref name)
    const reserved = "keldro_"
    const prefix = bytes.from_utf8(ref reserved)
    var internal = data.len() >= prefix.len()
    for i in 0..data.len() {
        const c = data.get(i)
        if i < prefix.len() && prefix.get(i) != c { internal = false }
        if c != 95 && !(c >= 65 && c <= 90) && !(c >= 97 && c <= 122) && !(c >= 48 && c <= 57) { return false }
    }
    return !internal
}

pub declare variadic(digits:ref string, total:int):boolean {
    const data = bytes.from_utf8(ref digits)
    var fixed = 0
    for i in 0..data.len() {
        fixed = fixed * 10 + (data.get(i) - 48) as int
        if fixed >= total { return false }
    }
    return fixed > 0
}
