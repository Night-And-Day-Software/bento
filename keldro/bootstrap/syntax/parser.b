@bake(lexer)
@bake(std.bytes)

-- Postorder tree. Each subtree occupies nodes[first..=root].
pub struct Node {
    pub kind:string
    pub start:int
    pub end:int
    pub first:int
}

pub struct Diagnostic {
    pub message:string
    pub start:int
    pub end:int
}

struct Part {
    pub kind:string
    pub word:string
    pub start:int
    pub end:int
}

struct Parser {
    pub parts:List<Part>
    pub pos:int
    pub nodes:List<Node>
    pub error:string
    pub depth:int
}

declare spelling(data:ref List<u8>, start:int, end:int):string {
    var raw = List<u8>.new()
    for i in start..end { raw.push(data.get(i)) }
    match bytes.to_utf8(ref raw) {
        case Ok(text) { return text }
        case Err(message) { panic(message) }
    }
}

declare precedence(k:ref string):int {
    if k == "Or" { return 1 }
    if k == "And" { return 2 }
    if k == "Equal" || k == "NotEqual" || k == "Less" || k == "Greater" || k == "Ge" || k == "Le" { return 3 }
    if k == "Pipe" { return 4 }
    if k == "Caret" { return 5 }
    if k == "Amp" { return 6 }
    if k == "Shl" || k == "Shr" { return 7 }
    if k == "Plus" || k == "Minus" { return 8 }
    if k == "Star" || k == "Slash" || k == "Percent" { return 9 }
    if k == "As" { return 10 }
    return 0
}

impl Parser {
    declare look(ref self, offset:int):string {
        if self.pos + offset >= self.parts.len() { return "Eof" }
        const part = self.parts.borrow(self.pos + offset)
        return part.kind.clone()
    }
    declare at(ref self, kind:string):boolean { return self.look(0) == kind }
    declare word(ref self, text:string):boolean {
        const part = self.parts.borrow(self.pos)
        return part.word == text
    }
    declare fail(ref mut self, message:string) {
        if self.error == "" { self.error = message }
    }
    declare take(ref mut self, kind:string):boolean {
        if self.error != "" || !self.at(kind) { return false }
        self.pos += 1
        return true
    }
    declare need(ref mut self, kind:string) {
        if !self.take(kind.clone()) { self.fail("expected {kind}") }
    }
    declare skip(ref mut self) {
        while self.take("Sep") {}
    }
    declare separator(ref mut self) {
        if !self.at("End") { self.need("Sep") }
        self.skip()
    }
    declare finish(ref mut self, kind:string, start:int, first:int) {
        if self.error != "" { return }
        const a = self.parts.borrow(start)
        var end = a.start
        if self.pos > start {
            const b = self.parts.borrow(self.pos - 1)
            end = b.end
        }
        self.nodes.push(Node { kind:kind; start:a.start; end:end; first:first })
    }
    declare leaf(ref mut self, kind:string) {
        const start = self.pos
        const first = self.nodes.len()
        self.need(kind.clone())
        self.finish(kind, start, first)
    }
    declare name(ref mut self) { self.leaf("Id") }
    declare segment(ref mut self) {
        const k = self.look(0)
        if k == "Str" || k == "ResultValue" { self.leaf(k); return }
        self.name()
    }
    declare path(ref mut self) {
        self.segment()
        while self.at("Dot") && self.look(1) != "Begin" && self.error == "" {
            self.pos += 1
            self.segment()
        }
    }
    declare enter(ref mut self):boolean {
        if self.depth >= 128 { self.fail("nesting limit exceeded") }
        if self.error != "" { return false }
        self.depth += 1
        return true
    }
    declare lifetime_name(ref mut self) {
        const start = self.pos
        const first = self.nodes.len()
        self.need("Id")
        self.finish("Lifetime", start, first)
    }
    declare angles(ref mut self, parameters:boolean) {
        if !self.take("Less") { return }
        loop {
            if self.take("At") { self.lifetime_name() } else {
                if parameters && self.at("Id") {
                    const start = self.pos
                    const first = self.nodes.len()
                    self.name()
                    self.finish("TypeParam", start, first)
                } else { self.annotation() }
            }
            if self.take("Colon") {
                if self.take("At") {
                    const start = self.pos
                    self.need("Id")
                    const first = self.nodes.len()
                    self.finish("Bound", start, first)
                } else {
                    const start = self.pos
                    const first = self.nodes.len()
                    self.path()
                    self.finish("TraitBound", start, first)
                }
            }
            if !self.take("Comma") { break }
        }
        self.need("Greater")
    }
    declare annotation(ref mut self) {
        if !self.enter() { return }
        const start = self.pos
        const first = self.nodes.len()
        if self.take("Ref") {
            self.take("Mut")
            if self.take("At") { self.lifetime_name() }
        }
        self.type_body()
        self.finish("Type", start, first)
        self.depth -= 1
    }
    declare type_body(ref mut self) {
        if self.take("LeftBracket") {
            self.annotation()
            self.need("Sep")
            self.leaf("Number")
            self.need("RightBracket")
            return
        }
        if self.word("fn") {
            self.pos += 1
            self.take("Mut")
            self.need("Open")
            if !self.at("Close") {
                self.annotation()
                while self.take("Comma") { self.annotation() }
            }
            self.need("Close")
            self.need("Colon")
            self.annotation()
            return
        }
        if self.take("Open") {
            self.annotation()
            self.need("Comma")
            while self.error == "" && !self.at("Close") {
                self.annotation()
                if !self.take("Comma") { break }
            }
            self.need("Close")
            return
        }
        if self.word("ptr") && self.look(1) == "Less" {
            self.name()
            self.need("Less")
            if !self.take("Mut") { self.need("Const") }
            self.annotation()
            self.need("Greater")
            return
        }
        if !self.take("Int") && !self.take("Str") { self.path() }
        self.angles(false)
    }
    declare parameters(ref mut self) {
        self.need("Open")
        if !self.at("Close") {
            loop {
                const start = self.pos
                const first = self.nodes.len()
                if self.take("Ref") { self.take("Mut") }
                if self.word("self") && self.look(1) != "Colon" {
                    self.name()
                } else {
                    self.name()
                    self.need("Colon")
                    self.annotation()
                }
                self.finish("Parameter", start, first)
                if !self.take("Comma") { break }
            }
        }
        self.need("Close")
    }
    declare signature(ref mut self) {
        self.parameters()
        if self.take("Colon") || self.take("Arrow") { self.annotation() }
    }
    declare arguments(ref mut self, closing:string) {
        self.skip()
        while self.error == "" && !self.at(closing.clone()) {
            self.expression(1)
            self.skip()
            if !self.take("Comma") { break }
            self.skip()
        }
        self.need(closing)
    }

    -- Only commit to type arguments when followed by a call or projection.
    declare applied(ref self):boolean {
        var depth = 1
        var i = 1
        while self.pos + i < self.parts.len() {
            const k = self.look(i)
            if k == "Less" { depth += 1 }
            if k == "Greater" {
                depth -= 1
                if depth == 0 {
                    const next = self.look(i + 1)
                    return next == "Open" || next == "Dot" || next == "Begin"
                }
            }
            if k == "Sep" || k == "Begin" || k == "End" || k == "And" || k == "Or" { return false }
            i += 1
        }
        return false
    }
    declare atom(ref mut self) {
        const start = self.pos
        const first = self.nodes.len()
        const k = self.look(0)
        if k == "Minus" || k == "Bang" || k == "Tilde" || k == "Star" || k == "Ref" || k == "Move" {
            self.pos += 1
            if k == "Ref" && self.take("Mut") {
                self.expression(11)
                self.finish("Unary.Mut", start, first)
                return
            }
            self.expression(11)
            self.finish("Unary.{k}", start, first)
            return
        }
        self.primary(start, first, k)
        self.postfix(start, first)
    }
    declare primary(ref mut self, start:int, first:int, k:string) {
        if self.take("StringStart") {
            while self.at("FieldStart") && self.error == "" {
                const field = self.pos
                const child = self.nodes.len()
                self.pos += 1
                if !self.at("FieldEnd") { self.expression(1) }
                self.need("FieldEnd")
                self.finish("Interpolation", field, child)
            }
            self.need("StringEnd")
            self.finish("Text", start, first)
            return
        }
        if self.take("Open") {
            self.skip()
            self.expression(1)
            self.skip()
            if self.take("Comma") {
                self.arguments("Close")
                self.finish("Tuple", start, first)
            } else {
                self.need("Close")
                self.finish("Group", start, first)
            }
            return
        }
        if self.take("LeftBracket") {
            self.arguments("RightBracket")
            self.finish("Array", start, first)
            return
        }
        if self.word("c") && self.look(1) == "Text" {
            self.pos += 1
            self.leaf("Text")
            self.finish("CString", start, first)
            return
        }
        if k == "Id" || k == "Str" || k == "ResultValue" || k == "Number" || k == "Decimal" || k == "Char" || k == "Text" || k == "True" || k == "False" {
            self.leaf(k)
            return
        }
        self.fail("expected expression")
    }
    declare postfix(ref mut self, start:int, first:int) {
        while self.error == "" {
            if self.take("Dot") {
                if self.at("Number") { self.leaf("Number") } else { self.name() }
                self.finish("Field", start, first)
                continue
            }
            if self.take("Open") {
                self.arguments("Close")
                self.finish("Call", start, first)
                continue
            }
            if self.take("LeftBracket") {
                self.expression(1)
                self.need("RightBracket")
                self.finish("Index", start, first)
                continue
            }
            if self.take("Question") {
                self.finish("Try", start, first)
                continue
            }
            if self.at("Less") && self.applied() {
                self.angles(false)
                self.finish("Apply", start, first)
                continue
            }
            if self.at("Begin") && self.record_literal() {
                self.pos += 1
                self.skip()
                while self.error == "" && !self.at("End") {
                    self.name()
                    self.need("Colon")
                    self.expression(1)
                    if !self.take("Comma") { self.separator() }
                }
                self.need("End")
                self.finish("Record", start, first)
                continue
            }
            break
        }
    }
    declare record_literal(ref self):boolean {
        var i = 1
        while self.look(i) == "Sep" { i += 1 }
        if self.look(i) == "End" {
            const prev = self.parts.borrow(self.pos - 1)
            const raw = bytes.from_utf8(ref prev.word)
            return raw.len() > 0 && raw.get(0) >= 65 && raw.get(0) <= 90
        }
        return self.look(i) == "Id" && self.look(i + 1) == "Colon"
    }
    declare expression(ref mut self, minimum:int) {
        if !self.enter() { return }
        const start = self.pos
        const first = self.nodes.len()
        self.atom()
        while self.error == "" {
            var op = self.look(0)
            var width = 1
            if op == "Greater" {
                const a = self.parts.borrow(self.pos)
                const b = self.parts.borrow(self.pos + 1)
                if a.end == b.start && (b.kind == "Greater" || b.kind == "Assign") {
                    width = 2
                    if b.kind == "Greater" { op = "Shr" } else { op = "Ge" }
                }
            }
            const level = precedence(ref op)
            if level < minimum { break }
            self.pos += width
            if op == "As" { self.annotation() } else { self.expression(level + 1) }
            self.finish("Binary.{op}", start, first)
        }
        self.depth -= 1
    }

    declare closure_ahead(ref self):boolean {
        var i = 0
        if self.at("LeftBracket") {
            while self.look(i) != "RightBracket" {
                if self.look(i) == "Eof" || self.look(i) == "Sep" { return false }
                i += 1
            }
            i += 1
        }
        if self.look(i) != "Open" { return false }
        if self.look(i + 1) == "Id" && self.look(i + 2) == "Colon" { return true }
        return self.look(i + 1) == "Close" && (self.look(i + 2) == "Colon" || self.look(i + 2) == "Assign")
    }
    declare initializer(ref mut self) {
        if !self.closure_ahead() { self.expression(1); return }
        const start = self.pos
        const first = self.nodes.len()
        if self.take("LeftBracket") {
            loop {
                const pos = self.pos
                const index = self.nodes.len()
                self.need("Ref")
                var mode = "SharedCapture"
                if self.take("Mut") { mode = "ExclusiveCapture" }
                self.name()
                self.finish(mode, pos, index)
                if !self.take("Comma") { break }
            }
            self.need("RightBracket")
        }
        self.parameters()
        if !self.take("Arrow") { self.need("Colon") }
        self.annotation()
        self.need("Assign")
        self.need("Greater")
        if self.at("Begin") { self.block() } else { self.expression(1) }
        self.finish("Closure", start, first)
    }
    declare block(ref mut self) {
        if !self.enter() { return }
        const start = self.pos
        const first = self.nodes.len()
        self.need("Begin")
        self.skip()
        while self.error == "" && !self.at("End") && !self.at("Eof") {
            self.statement()
            self.separator()
        }
        self.need("End")
        self.finish("Block", start, first)
        self.depth -= 1
    }
    declare statement(ref mut self) {
        if self.at("Begin") { self.block(); return }
        const start = self.pos
        const first = self.nodes.len()
        var kind = self.look(0)
        if self.take("Const") || self.take("Var") {
            self.name()
            const typed = self.take("Colon")
            if typed { self.annotation() }
            if self.take("Assign") {
                self.initializer()
            } else {
                if !typed || kind == "Const" { self.fail("expected initializer") }
            }
            self.finish(kind, start, first)
            return
        }
        if self.take("Return") {
            if !self.at("Sep") && !self.at("End") { self.expression(1) }
            self.finish(kind, start, first)
            return
        }
        if self.take("Break") || self.take("Continue") {
            -- No operand.
            self.finish(kind, start, first)
            return
        }
        if self.take("If") || self.take("While") {
            self.expression(1)
            self.block()
            if kind == "If" && self.error == "" {
                const saved = self.pos
                self.skip()
                if self.take("Else") { self.block() } else { self.pos = saved }
            }
            self.finish(kind, start, first)
            return
        }
        if self.take("Loop") {
            self.block()
            self.finish(kind, start, first)
            return
        }
        if self.word("unsafe") && self.look(1) == "Begin" {
            kind = "Unsafe"
            self.pos += 1
            self.block()
            self.finish(kind, start, first)
            return
        }
        if self.take("For") {
            self.name()
            self.need("In")
            self.expression(1)
            if self.take("Range") { self.expression(1) } else {
                if self.take("Inclusive") { kind = "ForInclusive"; self.expression(1) }
            }
            self.block()
            self.finish(kind, start, first)
            return
        }
        if self.take("Match") {
            self.expression(1)
            self.need("Begin")
            self.skip()
            if self.at("End") { self.fail("expected case") }
            while self.take("Case") {
                const arm = self.pos - 1
                const child = self.nodes.len()
                self.path()
                if self.take("Open") {
                    self.name()
                    while self.take("Comma") { self.name() }
                    self.need("Close")
                }
                self.block()
                self.finish("Case", arm, child)
                self.skip()
            }
            self.need("End")
            self.finish(kind, start, first)
            return
        }
        if self.take("Proof") {
            self.need("Begin")
            self.skip()
            loop {
                self.expression(1)
                self.separator()
                if self.error != "" || self.at("End") { break }
            }
            self.need("End")
            self.skip()
            self.need("Incorrect")
            self.block()
            self.finish(kind, start, first)
            return
        }
        self.expression(1)
        if self.error != "" { return }
        kind = self.look(0)
        const lhs = self.nodes.borrow(self.nodes.len() - 1)
        if kind == "Assign" || kind == "AddAssign" || kind == "SubAssign" || kind == "MulAssign" || kind == "DivAssign" || kind == "RemAssign" {
            if lhs.kind != "Id" && lhs.kind != "Index" && lhs.kind != "Field" && lhs.kind != "Unary.Star" { self.fail("expected assignment target"); return }
            self.pos += 1
            self.expression(1)
            self.finish(kind, start, first)
            return
        }
        if lhs.kind != "Call" && lhs.kind != "Try" { self.fail("expected call or assignment") }
        self.finish("Expression", start, first)
    }
    declare function(ref mut self, body:boolean) {
        self.name()
        self.angles(true)
        self.signature()
        if body { self.block(); return }
        if self.word("variadic") && self.error == "" {
            self.pos += 1
            self.need("Open")
            self.leaf("Number")
            self.need("Close")
        }
    }
    declare members(ref mut self, owner:string) {
        self.need("Begin")
        self.skip()
        if self.at("End") && (owner == "Trait" || owner == "Enum" || owner == "Extern") {
            self.fail("expected member")
        }
        while self.error == "" && !self.at("End") {
            const start = self.pos
            const first = self.nodes.len()
            var method = "Method"
            if self.at("Pub") && self.look(1) == "Declare" { self.pos += 1; method = "PublicMethod" }
            if self.take("Declare") {
                if self.take("Pub") { method = "PublicMethod" }
                self.function(owner != "Trait" && owner != "Extern")
                if owner == "Extern" { method = "Foreign" }
                self.finish(method, start, first)
                self.separator()
                continue
            }
            if owner == "Enum" {
                self.name()
                if self.at("Open") { self.parameters() }
                self.finish("Variant", start, first)
            } else {
                if owner == "Trait" || owner == "Extern" || owner == "Impl" { self.fail("expected declaration"); return }
                var field = "Member"
                if self.take("Pub") || owner == "RecordDecl" { field = "PublicMember" }
                self.name()
                self.need("Colon")
                self.annotation()
                if self.take("Assign") { self.expression(1) }
                self.finish(field, start, first)
            }
            self.separator()
        }
        self.need("End")
    }
    declare import_module(ref mut self) {
        self.need("Open")
        if self.at("Text") { self.leaf("Text") } else { self.path() }
        if self.take("Dot") {
            self.need("Begin")
            loop {
                self.name()
                if self.take("As") { self.name() }
                if !self.take("Comma") || self.at("End") { break }
            }
            self.need("End")
        } else {
            if self.take("As") { self.name() }
        }
        self.need("Close")
    }
    declare item(ref mut self) {
        const start = self.pos
        const first = self.nodes.len()
        const visible = self.take("Pub")
        const declared = self.take("Declare")
        if !visible { self.take("Pub") }
        var kind = self.look(0)
        if self.word("extern") && self.look(1) == "Text" {
            self.pos += 1
            if !self.word("\"C\"") { self.fail("expected C ABI"); return }
            self.pos += 1
            if declared {
                self.function(false)
                self.finish("Foreign", start, first)
            } else { self.members("Extern") }
            return
        }
        if self.word("impl") && self.look(1) != "Open" {
            kind = "Impl"
            self.pos += 1
            self.angles(true)
            self.path()
            if self.take("For") { kind = "TraitImpl"; self.name() }
            self.angles(false)
            self.members("Impl")
            self.finish(kind, start, first)
            return
        }
        if self.look(1) == "Id" && (self.word("struct") || (declared && (self.word("class") || kind == "Type" || kind == "Trait" || kind == "Enum"))) {
            if self.word("struct") { kind = "Struct" }
            if kind == "Type" { kind = "RecordDecl" }
            if self.word("class") { kind = "Class" }
            self.pos += 1
            self.name()
            self.angles(true)
            if self.take("Colon") {
                self.path()
                while self.take("Comma") { self.path() }
            }
            self.members(kind.clone())
            self.finish(kind, start, first)
            return
        }
        if declared && self.word("test") && (self.look(1) == "Begin" || self.look(1) == "Text") {
            kind = "Test"
            self.pos += 1
            if self.at("Text") { self.leaf("Text") }
            self.block()
            self.finish(kind, start, first)
            return
        }
        if declared {
            kind = "Function"
            self.function(true)
            self.finish(kind, start, first)
            return
        }
        self.fail("expected declaration or import")
    }
    declare pub module_tree(ref mut self) {
        self.skip()
        while self.at("Bake") && self.error == "" {
            const start = self.pos
            const first = self.nodes.len()
            self.pos += 1
            self.import_module()
            self.finish("Import", start, first)
            if !self.at("Eof") { self.need("Sep") }
            self.skip()
        }
        while self.error == "" && !self.at("Eof") {
            self.item()
            if !self.at("Eof") { self.need("Sep") }
            self.skip()
        }
        self.finish("Module", 0, 0)
    }
}

declare part(kind:string, start:int, end:int):Part {
    return Part { kind:kind; word:""; start:start; end:end }
}

declare issue(message:string, i:int):Diagnostic {
    return Diagnostic { message:message; start:i; end:i + 1 }
}

-- Keep literal text and format specs in the source. Lex embedded expressions
-- with absolute offsets so they use the same precedence and diagnostics.
declare string_parts(data:ref List<u8>, start:int, end:int, base:int, depth:int, metadata:boolean, parts:ref mut List<Part>):Result<int,Diagnostic> {
    var i = start + 1
    var fields = 0
    while i < end - 1 {
        const c = data.get(i) as int
        if c == '\\' as int {
            const e = data.get(i + 1) as int
            if e != 110 && e != 114 && e != 116 && e != 34 && e != 92 && e != 123 && e != 125 {
                return Err(issue("invalid string escape", base + i))
            }
            i += 2
            continue
        }
        if metadata || (c != 123 && c != 125) { i += 1; continue }
        if data.get(i + 1) as int == c { i += 2; continue }
        if c == 125 { return Err(issue("unmatched closing brace", base + i)) }
        if fields == 0 { parts.push(part("StringStart", base + start, base + start + 1)) }
        fields += 1
        parts.push(part("FieldStart", base + i, base + i + 1))
        const begin = i + 1
        var colon = -1
        var quote = 0
        var nesting = 0
        i += 1
        while i < end - 1 {
            const ch = data.get(i) as int
            if quote != 0 {
                if ch == quote { quote = 0 }
                if ch == 92 { i += 1 }
                i += 1
                continue
            }
            if ch == 34 || ch == 39 { quote = ch }
            if ch == 125 && nesting == 0 { break }
            if ch == 58 && nesting == 0 && colon < 0 { colon = i }
            if ch == 123 || ch == 40 || ch == 91 { nesting += 1 }
            if ch == 125 || ch == 41 || ch == 93 { nesting -= 1 }
            if nesting < 0 { return Err(issue("unexpected delimiter", base + i)) }
            i += 1
        }
        if i >= end - 1 { return Err(issue("unclosed interpolation", base + begin - 1)) }
        if colon < 0 { colon = i }
        const field = spelling(ref data, begin, colon)
        const count = tokenize(ref field, base + begin, depth + 1, ref mut parts)?
        parts.push(part("FieldEnd", base + colon, base + i + 1))
        i += 1
    }
    if fields == 0 {
        parts.push(part("Text", base + start, base + end))
    } else {
        parts.push(part("StringEnd", base + end - 1, base + end))
    }
    return Ok(fields)
}

declare tokenize(source:ref string, base:int, depth:int, parts:ref mut List<Part>):Result<int,Diagnostic> {
    if depth > 32 { return Err(issue("interpolation nesting limit exceeded", base)) }
    const data = bytes.from_utf8(ref source)
    match lexer.lex(ref source) {
        case Err(problem) {
            return Err(Diagnostic { message:problem.kind; start:base + problem.start; end:base + problem.end })
        }
        case Ok(tokens) {
            for i in 0..tokens.len() {
                const t = tokens.borrow(i)
                const start = base + t.start
                const end = base + t.end
                if t.kind == "Shr" || t.kind == "Ge" {
                    parts.push(part("Greater", start, start + 1))
                    var second = "Greater"
                    if t.kind == "Ge" { second = "Assign" }
                    parts.push(part(second, start + 1, end))
                    continue
                }
                if t.kind == "Text" {
                    var metadata = false
                    if parts.len() > 0 {
                        const prev = parts.borrow(parts.len() - 1)
                        metadata = prev.word == "test" || prev.word == "c"
                    }
                    if i >= 2 {
                        const before = tokens.borrow(i - 2)
                        if before.kind == "Bake" { metadata = true }
                    }
                    if i > 0 {
                        const previous = tokens.borrow(i - 1)
                        if previous.kind == "Id" && spelling(ref data, previous.start, previous.end) == "extern" {
                            parts.push(Part { kind:"Text"; word:spelling(ref data, t.start, t.end); start:start; end:end })
                            continue
                        }
                    }
                    const fields = string_parts(ref data, t.start, t.end, base, depth, metadata, ref mut parts)?
                    continue
                }
                if t.kind == "Decimal" && i > 0 {
                    const prev = tokens.borrow(i - 1)
                    if prev.kind == "Dot" {
                        var dot = t.start
                        while dot < t.end && data.get(dot) != 46 { dot += 1 }
                        if dot < t.end {
                            parts.push(part("Number", start, base + dot))
                            parts.push(part("Dot", base + dot, base + dot + 1))
                            parts.push(part("Number", base + dot + 1, end))
                            continue
                        }
                    }
                }
                var word = ""
                if t.kind == "Id" { word = spelling(ref data, t.start, t.end) }
                parts.push(Part { kind:t.kind.clone(); word:word; start:start; end:end })
            }
        }
    }
    return Ok(data.len())
}

declare pub parse(source:ref string):Result<List<Node>,Diagnostic> {
    var parts = List<Part>.new()
    const size = tokenize(ref source, 0, 0, ref mut parts)?
    parts.push(part("Eof", size, size))
    var p = Parser { parts:parts; pos:0; nodes:List<Node>.new(); error:""; depth:0 }
    p.module_tree()
    if p.error != "" {
        const bad = p.parts.borrow(p.pos)
        return Err(Diagnostic { message:p.error; start:bad.start; end:bad.end })
    }
    return Ok(p.nodes)
}
