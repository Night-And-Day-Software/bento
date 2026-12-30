@bake(std.bytes)

-- Half-open byte offsets into the original UTF-8 source. Keep spelling
-- (including quotes and leading zeroes) available to the parser.
pub struct Token {
    pub kind:string
    pub start:int
    pub end:int
}

declare token(kind:string, start:int, end:int):Token {
    return Token { kind:kind; start:start; end:end }
}

declare peek(src:ref List<u8>, i:int):int {
    if i >= src.len() { return -1 }
    return src.get(i) as int
}

declare digit(c:int):boolean { return c >= '0' as int && c <= '9' as int }
declare letter(c:int):boolean {
    return c == '_' as int || (c >= 'A' as int && c <= 'Z' as int) || (c >= 'a' as int && c <= 'z' as int)
}

declare keyword(word:ref string):string {
    if word == "trait" { return "Trait" }
    if word == "enum" { return "Enum" }
    if word == "match" { return "Match" }
    if word == "case" { return "Case" }
    if word == "proof" { return "Proof" }
    if word == "incorrect" { return "Incorrect" }
    if word == "result" { return "ResultValue" }
    if word == "true" { return "True" }
    if word == "false" { return "False" }
    if word == "if" { return "If" }
    if word == "else" { return "Else" }
    if word == "while" { return "While" }
    if word == "loop" { return "Loop" }
    if word == "for" { return "For" }
    if word == "in" { return "In" }
    if word == "break" { return "Break" }
    if word == "continue" { return "Continue" }
    if word == "type" { return "Type" }
    if word == "pub" { return "Pub" }
    if word == "declare" { return "Declare" }
    if word == "const" { return "Const" }
    if word == "var" { return "Var" }
    if word == "return" { return "Return" }
    if word == "ref" { return "Ref" }
    if word == "mut" { return "Mut" }
    if word == "move" { return "Move" }
    if word == "string" { return "Str" }
    if word == "int" { return "Int" }
    if word == "as" { return "As" }
    return "Id"
}

declare symbol(src:ref List<u8>, i:int):Token {
    const a = peek(ref src, i)
    const b = peek(ref src, i + 1)
    if a == '@' as int && b == 'b' as int && peek(ref src, i + 2) == 'a' as int && peek(ref src, i + 3) == 'k' as int && peek(ref src, i + 4) == 'e' as int { return token("Bake", i, i + 5) }
    if a == '.' as int && b == '.' as int && peek(ref src, i + 2) == '=' as int { return token("Inclusive", i, i + 3) }
    if a == '.' as int && b == '.' as int { return token("Range", i, i + 2) }
    if a == '=' as int && b == '=' as int { return token("Equal", i, i + 2) }
    if a == '!' as int && b == '=' as int { return token("NotEqual", i, i + 2) }
    if a == '<' as int && b == '=' as int { return token("Le", i, i + 2) }
    if a == '>' as int && b == '=' as int { return token("Ge", i, i + 2) }
    if a == '-' as int && b == '>' as int { return token("Arrow", i, i + 2) }
    if a == '&' as int && b == '&' as int { return token("And", i, i + 2) }
    if a == '|' as int && b == '|' as int { return token("Or", i, i + 2) }
    if a == '<' as int && b == '<' as int { return token("Shl", i, i + 2) }
    if a == '>' as int && b == '>' as int { return token("Shr", i, i + 2) }
    if a == '-' as int && b == '=' as int { return token("SubAssign", i, i + 2) }
    if a == '*' as int && b == '=' as int { return token("MulAssign", i, i + 2) }
    if a == '/' as int && b == '=' as int { return token("DivAssign", i, i + 2) }
    if a == '%' as int && b == '=' as int { return token("RemAssign", i, i + 2) }
    if a == '+' as int && b == '=' as int { return token("AddAssign", i, i + 2) }
    if a == '\n' as int { return token("Sep", i, i + 1) }
    if a == '?' as int { return token("Question", i, i + 1) }
    if a == '@' as int { return token("At", i, i + 1) }
    if a == '<' as int { return token("Less", i, i + 1) }
    if a == '>' as int { return token("Greater", i, i + 1) }
    if a == '[' as int { return token("LeftBracket", i, i + 1) }
    if a == ']' as int { return token("RightBracket", i, i + 1) }
    if a == '(' as int { return token("Open", i, i + 1) }
    if a == ')' as int { return token("Close", i, i + 1) }
    if a == '{' as int { return token("Begin", i, i + 1) }
    if a == '}' as int { return token("End", i, i + 1) }
    if a == ':' as int { return token("Colon", i, i + 1) }
    if a == ',' as int { return token("Comma", i, i + 1) }
    if a == '.' as int { return token("Dot", i, i + 1) }
    if a == '-' as int { return token("Minus", i, i + 1) }
    if a == '*' as int { return token("Star", i, i + 1) }
    if a == '/' as int { return token("Slash", i, i + 1) }
    if a == '%' as int { return token("Percent", i, i + 1) }
    if a == '!' as int { return token("Bang", i, i + 1) }
    if a == '&' as int { return token("Amp", i, i + 1) }
    if a == '|' as int { return token("Pipe", i, i + 1) }
    if a == '^' as int { return token("Caret", i, i + 1) }
    if a == '~' as int { return token("Tilde", i, i + 1) }
    if a == '+' as int { return token("Plus", i, i + 1) }
    if a == '=' as int { return token("Assign", i, i + 1) }
    if a == ';' as int { return token("Sep", i, i + 1) }
    return token("Invalid", i, scalar_end(ref src, i))
}

declare scalar_end(src:ref List<u8>, start:int):int {
    var i = start + 1
    while peek(ref src, i) >= 128 && peek(ref src, i) < 192 { i += 1 }
    return i
}

declare number_token(src:ref List<u8>, start:int):Token {
    var i = start
    while digit(peek(ref src, i)) { i += 1 }
    var decimal = false
    if peek(ref src, i) == '.' as int && digit(peek(ref src, i + 1)) {
        decimal = true
        i += 1
        while digit(peek(ref src, i)) { i += 1 }
    }
    if peek(ref src, i) == 'E' as int || peek(ref src, i) == 'e' as int {
        var j = i + 1
        if peek(ref src, j) == '+' as int || peek(ref src, j) == '-' as int { j += 1 }
        if digit(peek(ref src, j)) {
            decimal = true
            while digit(peek(ref src, j)) { j += 1 }
            i = j
        }
    }
    if decimal { return token("Decimal", start, i) }

    -- Compare significant digits to avoid overflowing during accumulation.
    var first = start
    while peek(ref src, first) == '0' as int { first += 1 }
    if i - first > 39 { return token("Invalid", start, i) }
    if i - first == 39 {
        const limit = "340282366920938463463374607431768211455"
        const digits = bytes.from_utf8(ref limit)
        for k in 0..39 {
            const d = src.get(first + k)
            if d < digits.get(k) { break }
            if d > digits.get(k) { return token("Invalid", start, i) }
        }
    }
    return token("Number", start, i)
}

declare char_token(src:ref List<u8>, start:int):Token {
    const c = peek(ref src, start + 1)
    if c < 0 || c == '\'' as int || c == '\n' as int || c == '\r' as int { return token("Invalid", start, start + 1) }
    var i = scalar_end(ref src, start + 1)
    if c == '\\' as int {
        const e = peek(ref src, i)
        if e != 'n' as int && e != 'r' as int && e != 't' as int && e != '0' as int && e != '\'' as int && e != '\\' as int {
            return token("Invalid", start, start + 1)
        }
        i += 1
    }
    if peek(ref src, i) != '\'' as int { return token("Invalid", start, start + 1) }
    return token("Char", start, i + 1)
}

declare line_end(c:int):boolean { return c < 0 || c == '\n' as int || c == '\r' as int || c == 0 }

declare text_token(src:ref List<u8>, start:int):Token {
    var i = start + 1
    var depth = 0
    var quote = 0
    while i < src.len() {
        const c = peek(ref src, i)
        if line_end(c) { break }
        i += 1
        if c == '\\' as int {
            if line_end(peek(ref src, i)) { break }
            i += 1
            continue
        }
        if quote != 0 {
            if c == quote { quote = 0 }
            continue
        }
        if c == '"' as int {
            if depth == 0 { return token("Text", start, i) }
            -- Leave an unmatched interpolation brace for the parser.
            var j = i
            while !line_end(peek(ref src, j)) && peek(ref src, j) != '"' as int { j += 1 }
            if peek(ref src, j) != '"' as int { return token("Text", start, i) }
            quote = c
        }
        if c == '\'' as int && depth > 0 { quote = c }
        if c == '{' as int {
            if depth == 0 && peek(ref src, i) == '{' as int { i += 1; continue }
            depth += 1
        }
        if c == '}' as int && depth > 0 { depth -= 1 }
    }
    return token("Invalid", start, start + 1)
}

declare scan(src:ref List<u8>, i:int):Token {
    const c = peek(ref src, i)
    if letter(c) {
        var raw = List<u8>.new()
        var j = i
        while letter(peek(ref src, j)) || digit(peek(ref src, j)) {
            raw.push(src.get(j))
            j += 1
        }
        match bytes.to_utf8(ref raw) {
            case Ok(word) { return token(keyword(ref word), i, j) }
            case Err(_) { panic("invalid ASCII identifier") }
        }
    }
    if digit(c) { return number_token(ref src, i) }
    if c == '"' as int { return text_token(ref src, i) }
    if c == '\'' as int { return char_token(ref src, i) }
    return symbol(ref src, i)
}

declare pub lex(source:ref string):Result<List<Token>,Token> {
    const src = bytes.from_utf8(ref source)
    var tokens = List<Token>.new()
    var i = 0
    while i < src.len() {
        const c = peek(ref src, i)
        if c == ' ' as int || c == '\t' as int || c == '\r' as int { i += 1; continue }
        if c == '-' as int && peek(ref src, i + 1) == '-' as int {
            if peek(ref src, i + 2) == '[' as int {
                const start = i
                i += 3
                while i < src.len() && !(peek(ref src, i) == ']' as int && peek(ref src, i + 1) == '-' as int && peek(ref src, i + 2) == '-' as int) {
                    i += 1
                }
                if i == src.len() { return Err(token("UnterminatedComment", start, start + 3)) }
                i += 3
            } else {
                while i < src.len() && peek(ref src, i) != '\n' as int { i += 1 }
            }
            continue
        }
        const item = scan(ref src, i)
        if item.kind == "Invalid" { return Err(item) }
        i = item.end
        tokens.push(item)
    }
    return Ok(tokens)
}
