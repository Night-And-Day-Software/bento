@bake(std.bytes)

-- Canonical keys retain the access mode of each payload, but lifetime
-- names remain local to the signature that introduced them.
pub declare key(ty:string, mode:string):string {
    if mode == "ref" { return "ref {ty}" }
    if mode == "mut" { return "ref mut {ty}" }
    return ty
}
declare slice(data:ref List<u8>, start:int, end:int):string {
    var out = List<u8>.new()
    for i in start..end { out.push(data.get(i)) }
    match bytes.to_utf8(ref out) {
        case Ok(s) { return s }
        case Err(e) { panic(e) }
    }
}
pub declare family(ty:string):string {
    const raw = bytes.from_utf8(ref ty)
    if raw.len() > 0 && raw.get(0) == 40 { return "(" }
    if raw.len() > 0 && raw.get(0) == 91 { return "[" }
    for i in 0..raw.len() {
        if raw.get(i) == 60 { return slice(ref raw, 0, i) }
    }
    return ""
}
pub declare heap(ty:string):boolean {
    const name = family(ty)
    return name == "List" || name == "Box"
}
pub declare slot(ty:string, pos:int):(string,string) {
    const raw = bytes.from_utf8(ref ty)
    var depth = 0
    var start = 0
    var current = 1
    for i in 0..raw.len() {
        const ch = raw.get(i)
        if depth == 1 && (ch == 44 || ch == 62 || ch == 41 || ch == 59 || ch == 93) {
            if current == pos {
                if i - start >= 8 && slice(ref raw, start, start + 8) == "ref mut " { return (slice(ref raw, start + 8, i), "mut") }
                if i - start >= 4 && slice(ref raw, start, start + 4) == "ref " { return (slice(ref raw, start + 4, i), "ref") }
                return (slice(ref raw, start, i), "")
            }
            current += 1
            start = i + 1
        }
        if ch == 60 || ch == 40 || ch == 91 {
            if depth == 0 { start = i + 1 }
            depth += 1
        }
        if ch == 62 || ch == 41 || ch == 93 { depth -= 1 }
    }
    return ("", "")
}

pub declare exclusive(ty:string):boolean {
    const family_name = family(ty.clone())
    if family_name != "Option" && family_name != "Result" && family_name != "Box" && family_name != "List" { return false }
    const inner = slot(ty.clone(), 1)
    if inner.1 == "mut" || exclusive(inner.0) { return true }
    if family_name == "Result" {
        const err = slot(ty, 2)
        return err.1 == "mut" || exclusive(err.0)
    }
    return false
}

pub declare position(names:ref List<string>, name:string):int {
    for j in 0..names.len() { if names.get(j) == name { return j } }
    return -1
}
pub declare arguments(ty:string, count:int):List<string> {
    var args = List<string>.new()
    for j in 0..count {
        const arg = slot(ty.clone(), j + 1)
        args.push(arg.0)
    }
    return args
}
pub declare apply(base:string, args:ref List<string>):string {
    if args.len() == 0 { return base }
    if base == "[" && args.len() == 2 {
        const ty = args.get(0)
        const size = args.get(1)
        return "[{ty};{size}]"
    }
    var name = "{base}<"
    if base == "(" { name = "(" }
    for j in 0..args.len() {
        const arg = args.get(j)
        if j > 0 { name = "{name}," }
        name = "{name}{arg}"
    }
    if base == "(" {
        if args.len() == 1 { return "{name},)" }
        return "{name})"
    }
    return "{name}>"
}
pub declare substitute(ty:string, names:ref List<string>, args:ref List<string>):string {
    if names.len() == 0 { return ty }
    const pos = position(ref names, ty.clone())
    if pos >= 0 { return args.get(pos) }
    const base = family(ty.clone())
    if base == "" { return ty }
    var parts = List<string>.new()
    loop {
        const item = slot(ty.clone(), parts.len() + 1)
        if item.0 == "" { break }
        const inner = substitute(item.0, ref names, ref args)
        parts.push(key(inner, item.1))
    }
    return apply(base, ref parts)
}

-- Bind repeated parameters consistently, including inside nested shapes.
pub declare unify(pattern:string, actual:string, names:ref List<string>, args:ref mut List<string>):boolean {
    const pos = position(ref names, pattern.clone())
    if pos >= 0 {
        if args.get(pos) == "" { args.set(pos, actual.clone()) }
        return args.get(pos) == actual
    }
    const base = family(pattern.clone())
    if base == "" { return pattern == actual }
    if base != family(actual.clone()) { return false }
    var j = 1
    loop {
        const want = slot(pattern.clone(), j)
        const got = slot(actual.clone(), j)
        if want.0 == "" || got.0 == "" { return want.0 == got.0 }
        if want.1 != got.1 || !unify(want.0, got.0, ref names, ref mut args) { return false }
        j += 1
    }
}
