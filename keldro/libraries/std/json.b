@bake(std.bytes)

-- Objects store alternating key and value nodes in source order.
pub struct Value {
    tag:string
    raw:List<u8>
    children:List<Value>
}

impl Value {
    declare new(tag:string, raw:List<u8>):Self {
        return Self { tag:tag; raw:raw; children:List<Value>.new() }
    }
    declare pub kind(ref self):string { return self.tag.clone() }
    declare pub string_bytes(ref self):Result<List<u8>,string> {
        if self.tag != "string" { return Err("expected JSON string") }
        return Ok(self.raw.clone())
    }
    declare pub as_int(ref self):Result<int,string> {
        if self.tag != "number" { return Err("expected JSON number") }
        -- Accumulate negatively so the minimum signed integer fits.
        const negative = self.raw.get(0) == 45
        var i = 0
        var last = 7
        if negative { i = 1; last = 8 }
        var n = 0
        while i < self.raw.len() {
            const d = self.raw.get(i) as int - 48
            if d < 0 || d > 9 { return Err("expected integer syntax") }
            if n < -922337203685477580 || (n == -922337203685477580 && d > last) {
                return Err("integer out of range")
            }
            n = n * 10 - d
            i += 1
        }
        if negative { return Ok(n) }
        return Ok(-n)
    }
    declare pub len(ref self):int {
        if self.tag == "object" { return self.children.len() / 2 }
        return self.children.len()
    }
    declare pub at(ref self, index:int):Option<Value> {
        if index < 0 || index >= self.len() { return None }
        if self.tag == "object" { return Some(self.children.get(index * 2 + 1)) }
        return Some(self.children.get(index))
    }
    declare pub key_at(ref self, index:int):Option<Value> {
        if self.tag != "object" || index < 0 || index >= self.len() { return None }
        return Some(self.children.get(index * 2))
    }
    declare pub get(ref self, key:ref string):Option<Value> {
        if self.tag != "object" { return None }
        const wanted = bytes.from_utf8(ref key)
        var i = self.children.len()
        while i > 0 {
            i -= 2
            const k = self.children.borrow(i)
            if k.raw.len() != wanted.len() { continue }
            var j = 0
            while j < wanted.len() && k.raw.get(j) == wanted.get(j) { j += 1 }
            if j == wanted.len() { return Some(self.children.get(i + 1)) }
        }
        return None
    }
    declare pub as_string(ref self):Result<string,string> {
        if self.tag != "string" { return Err("expected JSON string") }
        return bytes.to_utf8(ref self.raw)
    }
    declare pub number_text(ref self):Result<string,string> {
        if self.tag != "number" { return Err("expected JSON number") }
        return bytes.to_utf8(ref self.raw)
    }
    declare pub as_bool(ref self):Result<boolean,string> {
        if self.tag != "boolean" { return Err("expected JSON boolean") }
        return Ok(self.raw.get(0) == 116)
    }
    declare pub push(ref mut self, item:Value) {
        if self.tag != "array" { panic("expected JSON array") }
        self.children.push(item)
    }
    declare pub insert(ref mut self, key:string, item:Value) {
        if self.tag != "object" { panic("expected JSON object") }
        self.children.push(text(ref key))
        self.children.push(item)
    }

    declare pub array():Value { return Self.new("array", List<u8>.new()) }
    declare pub object():Value { return Self.new("object", List<u8>.new()) }
    declare pub null():Value { return Self.new("null", List<u8>.new()) }
    declare pub text(value:ref string):Value { return Self.new("string", bytes.from_utf8(ref value)) }
    declare pub bool_value(value:boolean):Value {
        const word = "{value}"
        return Self.new("boolean", bytes.from_utf8(ref word))
    }
    declare pub integer(value:int):Value {
        const word = "{value}"
        return Self.new("number", bytes.from_utf8(ref word))
    }
}
declare pub array():Value { return Value.array() }
declare pub object():Value { return Value.object() }
declare pub null():Value { return Value.null() }
declare pub text(value:ref string):Value { return Value.text(ref value) }
declare pub bool_value(value:boolean):Value { return Value.bool_value(value) }
declare pub integer(value:int):Value { return Value.integer(value) }

-- -1 is distinct from every byte, including escaped U+0000.
declare peek(src:ref List<u8>, pos:int):int {
    if pos >= src.len() { return -1 }
    return src.get(pos) as int
}
declare skip(src:ref List<u8>, pos:ref mut int) {
    while true {
        const c = peek(ref src, pos)
        if c != 32 && c != 9 && c != 10 && c != 13 { break }
        pos += 1
    }
}
declare hex4(src:ref List<u8>, pos:ref mut int):Result<int,string> {
    var n = 0
    for i in 0..4 {
        const c = peek(ref src, pos)
        n *= 16
        if c >= 48 && c <= 57 { n += c - 48; pos += 1; continue }
        if c >= 65 && c <= 70 { n += c - 55; pos += 1; continue }
        if c >= 97 && c <= 102 { n += c - 87; pos += 1; continue }
        return Err("invalid Unicode escape at byte {pos}")
    }
    return Ok(n)
}
declare scalar(out:ref mut List<u8>, n:int) {
    if n < 128 { out.push(n as u8); return }
    if n < 2048 { out.push((192 + n / 64) as u8) }
    else {
        if n < 65536 { out.push((224 + n / 4096) as u8) }
        else {
            out.push((240 + n / 262144) as u8)
            out.push((128 + n / 4096 % 64) as u8)
        }
        out.push((128 + n / 64 % 64) as u8)
    }
    out.push((128 + n % 64) as u8)
}
impl Value {
    declare quoted(src:ref List<u8>, pos:ref mut int):Result<Value,string> {
        if peek(ref src, pos) != 34 { return Err("expected string at byte {pos}") }
        pos += 1
        var out:List<u8> = []
        while pos < src.len() {
            const c = peek(ref src, pos)
            if c < 32 { return Err("unescaped control at byte {pos}") }
            pos += 1
            if c == 34 { return Ok(Self.new("string", out)) }
            if c != 92 { out.push(c as u8); continue }
            const e = peek(ref src, pos)
            const escape_pos:int = pos
            pos += 1
            if e == 34 || e == 47 || e == 92 { out.push(e as u8); continue }
            if e == 98 { out.push(8); continue }
            if e == 102 { out.push(12); continue }
            if e == 110 { out.push(10); continue }
            if e == 114 { out.push(13); continue }
            if e == 116 { out.push(9); continue }
            if e == 117 {
                var n = hex4(ref src, ref mut pos)?
                if n >= 55296 && n <= 56319 {
                    if peek(ref src, pos) != 92 || peek(ref src, pos + 1) != 117 {
                        return Err("missing low surrogate at byte {pos}")
                    }
                    pos += 2
                    const low = hex4(ref src, ref mut pos)?
                    if low < 56320 || low > 57343 { return Err("invalid low surrogate at byte {pos}") }
                    n = 65536 + (n - 55296) * 1024 + low - 56320
                }
                if n >= 56320 && n <= 57343 { return Err("unexpected low surrogate at byte {pos}") }
                scalar(ref mut out, n)
                continue
            }
            return Err("invalid escape at byte {escape_pos}")
        }
        return Err("unterminated string at byte {pos}")
    }
}

declare digit(c:int):boolean { return c >= 48 && c <= 57 }
declare digits(src:ref List<u8>, pos:ref mut int):boolean {
    const start:int = pos
    while digit(peek(ref src, pos)) { pos += 1 }
    return pos != start
}
declare literal(src:ref List<u8>, pos:ref mut int, word:string):boolean {
    const expected = bytes.from_utf8(ref word)
    var i = 0
    while i < expected.len() {
        if peek(ref src, pos) != expected.get(i) as int { return false }
        pos += 1
        i += 1
    }
    return true
}
declare hex_digit(n:int):u8 {
    if n < 10 { return (48 + n) as u8 }
    return (87 + n) as u8
}

impl Value {
    declare numeric(src:ref List<u8>, pos:ref mut int):Result<Value,string> {
        var start:int = pos
        if peek(ref src, pos) == 45 { pos += 1 }
        if peek(ref src, pos) == 48 { pos += 1 }
        else {
            if !digits(ref src, ref mut pos) { return Err("expected digit at byte {pos}") }
        }
        if peek(ref src, pos) == 46 {
            pos += 1
            if !digits(ref src, ref mut pos) { return Err("expected fraction at byte {pos}") }
        }
        const e = peek(ref src, pos)
        if e == 101 || e == 69 {
            pos += 1
            const sign = peek(ref src, pos)
            if sign == 43 || sign == 45 { pos += 1 }
            if !digits(ref src, ref mut pos) { return Err("expected exponent at byte {pos}") }
        }
        var raw:List<u8> = []
        while start < pos {
            raw.push(src.get(start))
            start += 1
        }
        return Ok(Self.new("number", raw))
    }

    declare read(src:ref List<u8>, pos:ref mut int, depth:int):Result<Value,string> {
        skip(ref src, ref mut pos)
        const c = peek(ref src, pos)
        if c == 34 { return Self.quoted(ref src, ref mut pos) }
        if c == 45 || digit(c) { return Self.numeric(ref src, ref mut pos) }
        if c == 110 && literal(ref src, ref mut pos, "null") { return Ok(null()) }
        if c == 116 && literal(ref src, ref mut pos, "true") { return Ok(bool_value(true)) }
        if c == 102 && literal(ref src, ref mut pos, "false") { return Ok(bool_value(false)) }
        if c != 91 && c != 123 { return Err("expected JSON value at byte {pos}") }
        if depth >= 128 { return Err("JSON nesting limit at byte {pos}") }
        const keyed = c == 123
        var node = array()
        if keyed { node = object() }
        const end = c + 2
        pos += 1
        skip(ref src, ref mut pos)
        if peek(ref src, pos) == end { pos += 1; return Ok(node) }
        while true {
            if keyed {
                const key = Self.quoted(ref src, ref mut pos)?
                node.children.push(key)
                skip(ref src, ref mut pos)
                if peek(ref src, pos) != 58 { return Err("expected colon at byte {pos}") }
                pos += 1
            }
            const item = Self.read(ref src, ref mut pos, depth + 1)?
            node.children.push(item)
            skip(ref src, ref mut pos)
            const sep = peek(ref src, pos)
            if sep == end { pos += 1; break }
            if sep != 44 { return Err("expected comma or closing delimiter at byte {pos}") }
            pos += 1
            skip(ref src, ref mut pos)
        }
        return Ok(node)
    }

    declare pub parse(source:ref string):Result<Value,string> {
        const src = bytes.from_utf8(ref source)
        var pos = 0
        const node = Self.read(ref src, ref mut pos, 0)?
        skip(ref src, ref mut pos)
        if pos != src.len() { return Err("trailing input at byte {pos}") }
        return Ok(node)
    }

    declare emit(ref self, out:ref mut List<u8>) {
        if self.tag == "null" {
            out.push(110); out.push(117); out.push(108); out.push(108)
            return
        }
        const keyed = self.tag == "object"
        if keyed || self.tag == "array" {
            if keyed { out.push(123) } else { out.push(91) }
            var i = 0
            while i < self.children.len() {
                if i > 0 {
                    if keyed && i % 2 == 1 { out.push(58) } else { out.push(44) }
                }
                const child = self.children.borrow(i)
                child.emit(ref mut out)
                i += 1
            }
            if keyed { out.push(125) } else { out.push(93) }
            return
        }
        const quoted_text = self.tag == "string"
        if quoted_text { out.push(34) }
        var j = 0
        while j < self.raw.len() {
            const c = self.raw.get(j)
            j += 1
            if c < 32 {
                out.push(92); out.push(117); out.push(48); out.push(48)
                out.push(hex_digit(c as int / 16))
                out.push(hex_digit(c as int % 16))
                continue
            }
            if c == 34 || c == 92 { out.push(92) }
            out.push(c)
        }
        if quoted_text { out.push(34) }
    }
    declare pub stringify(ref self):string {
        var out:List<u8> = []
        self.emit(ref mut out)
        match bytes.to_utf8(ref out) {
            case Ok(encoded) { return encoded }
            case Err(_) { panic("JSON encoding failed") }
        }
    }
}

declare pub parse(source:ref string):Result<Value,string> { return Value.parse(ref source) }
declare pub stringify(value:ref Value):string { return value.stringify() }

declare pub number_value(source:ref string):Result<Value,string> {
    const value = parse(ref source)?
    if value.kind() != "number" { return Err("expected JSON number") }
    return Ok(value)
}
