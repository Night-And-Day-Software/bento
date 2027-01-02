# Parcel Language Specification (v0.1)

Parcel is a statically typed, ahead-of-time compiled, general-purpose language with ownership-based memory management, no garbage collector, and native code generation. This is a proposed specification. The implementation covers a growing subset of it, and its compiler is self-hosting on x86-64 Linux ([§26](#26-self-hosting)).

## 1. Identity

See the [name and extension decision](NAME.md).

| Property | Specification |
|---|---|
| Name | Parcel |
| Extension | `.parcel` |
| Compiler | `parcel`, written in Parcel |
| Bootstrap language | Rust |
| Backend | Cranelift or LLVM |
| Type system | Static, strong, inferred |
| Memory | Ownership and borrowing; no GC |
| Runtime | Minimal |
| Targets | Linux, Windows, macOS |
| Self-hosting | Verified on x86-64 Linux |

## 2. Principles

Fast compilation, readable syntax, predictable destruction, explicit heap allocation, native binaries without a VM, mathematical contracts, and minimal compiler complexity.

## 3. Example

```parcel
@bake(std.io)
@bake(math)

const PI:number = 3.14159265

declare type Point {
    x:number
    y:number
}

declare pub distance(a:Point, b:Point):number {
    const dx = b.x - a.x
    const dy = b.y - a.y
    return math.sqrt(dx * dx + dy * dy)
}

declare main() {
    const a = Point { x: 0; y: 0 }
    const b = Point { x: 3; y: 4 }
    io.println(distance(a, b))
}
```

## 4. Lexical syntax

Keywords: `declare pub const var type class enum trait if else match case for while loop in break continue return proof incorrect result move ref mut self true false none as unsafe extern test`.

Identifiers are case-sensitive and match `[a-zA-Z_][a-zA-Z0-9_]*`. Newlines separate statements; semicolons separate statements on the same line. Braces delimit blocks. Indentation is insignificant.

```parcel
-- Single-line comment
--[
    Multiline comment
]--
--- Documentation comment
```

## 5. Bindings

```parcel
const hi:number = 42
var testing = 24
testing = 48
const input = io.readln()
```

`const` is immutable, not necessarily compile-time evaluated. `var` is mutable. Both support inference. Uninitialized locals require definite initialization before use.

## 6. Types

| Type | Meaning |
|---|---|
| `i8`, `i16`, `i32`, `i64`, `i128` | Signed integers |
| `u8`, `u16`, `u32`, `u64`, `u128` | Unsigned integers |
| `isize`, `usize` | Pointer-sized integers |
| `f32`, `f64` | Floating point |
| `number` | Alias for `f64` |
| `int` | Alias for `i64` |
| `boolean` | Boolean |
| `char` | Unicode scalar |
| `string` | Owned UTF-8 string |
| `void` | No returned value |
| `never` | Non-returning type |

Integer literals default to `int`; decimal literals default to `number` unless context specifies otherwise. Numeric conversions are explicit; narrowing requires checked conversion or an explicit library operation.

```parcel
const array:[int; 3] = [1, 2, 3]
var numbers:List<int> = [1, 2, 3]
const pair:(int, string) = (42, "hello")
const optional:Option<int> = none
const x:int = 42
const y = x as number
```

### Bootstrap arrays, tuples and indexing

Fixed arrays use `[T; N]` with a positive integer literal length. All elements have the same type. An expected array type supplies the element type. Otherwise the first element determines it. Tuples use positional types and can mix values of different types. A trailing comma distinguishes a one-element tuple `(x,)` from a grouped expression `(x)`. The same distinction applies to the tuple type `(int,)`.

```parcel
declare main() {
    var rows:[(int, string); 2] = [(3, "first"), (5, "second")]
    const i = 1
    rows[i].0 += rows[0].0
    const label = rows[i].1.clone()
}
```

Array indices are zero-based integers. Tuple fields use zero-based positions such as `.0` and `.1`. Literal indices and tuple positions are checked at compile time. Other array indices are evaluated once, converted to `usize` with checked conversion, and checked against the length before access. An invalid runtime index stops the program. Indexed assignment checks indices left to right and evaluates the right-hand side before taking exclusive access for the write.

Literal indices and tuple fields follow the record rules for partial moves, assignment and borrowing in [§9](#9-ownership-and-borrowing). A runtime index borrows a possible element, so all candidates must be initialized and available for that borrow. Copyable values can be read directly. Borrow or clone an owned string selected at runtime. Moving it out requires a literal index.

Arrays and tuples use the bootstrap compiler's flattened record layout. Each array or tuple can contain up to 1024 scalar slots including nested fields. Empty fixed aggregates are unsupported. A [borrowed slice](#slices-and-iterators) of a nonempty array can be empty. See [§19](#bootstrap-boxes-and-lists) for growable lists. See the [runnable example](../examples/aggregates.parcel).

### Bootstrap scalar rules

Use single quotes for one Unicode scalar, as in `'界'`. Character escapes include `\n`, `\r`, `\t`, `\0`, `\\` and `\'`. Decimal floating-point literals may include a signed exponent. A binding, argument, field, return type or typed operand supplies literal context. An integer literal can initialize a floating-point value. Values of different numeric types require explicit conversion. The bootstrap targets 64-bit hosts and treats `isize` and `usize` as distinct types.

`void` and `never` are result annotations. A `never` function must diverge on every path, for example with `loop {}` or a call to another `never` function. Neither annotation can be used for a stored value.

## 7. Functions

Functions are private by default. Write `pub declare` to export a function and `-> T` for its result. An omitted result means `void`. The bootstrap compiler also accepts `declare pub` and `:T` returns.

```parcel
declare add(a: number, b: number) -> number {
    return a + b
}
pub declare multiply(a: number, b: number) -> number {
    return a * b
}
declare greet(name:string = "World") {
    io.println("Hello, {name}")
}
const double = (x:int):int => x * 2
declare identity<T>(value:T):T {
    return value
}
declare main() {
    io.println("Hello, World!")
}
```

### Local closures

Local closures have explicit parameter and result types. Use an expression after `=>` or a block with ordinary statements and explicit returns. A `void` block can fall through. Calls evaluate arguments once. Each unannotated closure has a distinct inferred record type. A closure body can declare another closure. The inner closure captures the nearest visible binding when its declaration runs. If only the inner closure uses a local from outside both closures, the outer closure still captures it. Each level follows its own capture list.

A `const` closure has a shared receiver. A `var` closure has an exclusive receiver and can update captured state across calls. By default, closures copy scalars and move owners at definition time. Updating a captured copy leaves the original binding unchanged. Neither receiver permits moving an owner out of the closure.

```parcel
declare main() {
    const offset = 2
    const add = (x:int):int => x + offset
    const answer = add(40)
}
```

For access to the original binding, put a capture list before the parameters. Use `[ref name]` for shared access or `[ref mut name]` for exclusive access. Exclusive captures require a `var` closure and a mutable source. Each listed local must be used and may appear once. Unlisted locals still capture by value. Ordinary borrowing rules apply until the last use of the closure or a reference derived from it. See the [closure tests](../examples/closure_tests.parcel).

```parcel
declare main() {
    var total = 0
    var add = [ref mut total] (amount:int):int => {
        total += amount
        return total
    }
    add(20)
    add(22)
    if total != 42 { panic("expected 42") }
}
```

An alternative entry point is `declare main(args:List<string>):int`.

### Signatures on borrowed local closures

A literal with an explicit borrow list can have a local signature annotation.
Use `const` with `fn` and `var` with `fn mut`. Parameter and result types must
match the literal. The annotation checks the signature and preserves the
concrete closure type, including its loans. It does not create an owned
function value. Returning the closure as an owned callable, passing it to
an owned callable parameter or assigning it to an owned callable is an error.

```parcel
declare main() {
    var n = 41
    const read:fn():int = [ref n] ():int => n
    if read() != 41 { panic("expected 41") }
    var bump:fn mut():int = [ref mut n] ():int => { n += 1; return n }
    bump()
    if n != 42 { panic("expected 42") }
}
```

### Function values

Use `fn(int):int` for a callable taking one integer and returning an integer. List parameter types in order, use `fn():int` for no arguments and `fn(int):void` for no result. A bare non-generic Parcel function name produces a function value. A shared closure converts to a function value when a binding, argument, assignment or return requires that signature. Calls borrow the value, so it can be called repeatedly.

```parcel
declare apply(f:fn(int):int, x:int):int { return f(x) }

declare main() {
    const base = 10
    const make = (offset:int):fn(int):int => {
        const add = (x:int):int => x + base + offset
        return add
    }
    const plus = make(2)
    if apply(plus, 30) != 42 { panic("expected 42") }
}
```

Use `fn mut(int):int` for a callable that can update its captures. Each call borrows the callable exclusively. Call it through a `var` binding or a `ref mut` parameter. To call an owned parameter, bind it to a local `var` first. A named function or a shared closure also works where a `fn mut` signature is expected. A mutable closure cannot convert to shared `fn`.

```parcel
declare counter(start:int):fn mut(int):int {
    var add = (step:int):int => {
        start += step
        return start
    }
    return add
}
declare advance(f:ref mut fn mut(int):int):int { return f(2) }
declare main() {
    var count = counter(39)
    if count(1) != 40 { panic("expected 40") }
    if advance(ref mut count) != 42 { panic("expected 42") }
}
```

The bootstrap compiler uses a private tagged representation per signature and receiver mode with inline capture storage. Moving or copying the value follows the ownership rules for that representation. Parameters and non-void results must be owned. Conversion to owned `fn` and `fn mut` values rejects borrowed environments and captures containing custom destructors. Recursive inline layouts, including a closure capturing a function value of its own signature, are unsupported. The representation has no stable C ABI. See the [function tests](../examples/function_tests.parcel).

## 8. Mathematical contracts

```parcel
declare pub divide(a:number, b:number):number {
    proof {
        b != 0
    } incorrect {
        return 0
    }
    return a / b
}

declare pub addition(a:int, b:int):int {
    proof {
        result == a + b
    } incorrect {
        panic("Addition contract failed")
    }
    return a + b
}

declare pub sqrt(x:number):number {
    proof {
        x >= 0
        result >= 0
    } incorrect {
        panic("Invalid square root")
    }
    return math.sqrt(x)
}
```

Conditions without `result` are preconditions; conditions containing it are postconditions evaluated before returning. Conditions are combined with AND and must be side-effect-free. Failure executes `incorrect`, which must terminate the function. Statically proven conditions may be eliminated; unknown conditions remain runtime checks. Initially implement checked contracts, not a full theorem prover. An SMT solver may be introduced later. The [runnable example](../examples/contracts.parcel) demonstrates both phases.

### Bootstrap contract rules

A function or method can start with one nonempty `proof` block followed by `incorrect`. Separate conditions with newlines or semicolons. Each must be boolean. Conditions can read parameters and fields and use literals, operators and casts. Calls, cloning, construction, explicit borrowing and moves are rejected. A postcondition observes parameter values at return time, including mutations through references. Ordinary ownership and lifetime checks apply.

Within each phase, conditions run in source order and stop at the first false value. A normal return evaluates its expression once and stores the candidate in `result` for the postconditions. These checks cover early returns and returns inside loops. A void or never function can only have preconditions.

The handler sees parameters. It cannot use `result` or body locals. Every path must return or diverge. A fallback return bypasses the contract and cleans up any discarded candidate. `panic(message)` writes the string to standard error and aborts without unwinding. Checked arithmetic traps, including overflow, follow §15 and bypass the handler.

### Compile-time checks

Import `std.compile` for hybrid proofs and strictly compile-time assertions. See the [runnable example](../examples/compile.parcel).

```parcel
@bake(std.compile)

declare main() {
    proof { 2 + 3 == 5 } incorrect { compile.prevent() }
    compile.assert(6 * 7 == 42, "Unexpected product")
}
```

`compile.prevent()` takes no arguments and must be the sole statement in the `incorrect` handler of a leading proof. This selects hybrid checking for that function. Ordinary handlers such as `return 0` and `panic("invalid input")` keep the runtime behavior above.

```parcel
@bake(std.compile)

declare testProofChecker(a:int):int {
    proof { a != 0 } incorrect { compile.prevent() }
    return a
}

declare main() {
    testProofChecker(5)       -- Proven true, no runtime check
    var value = 2
    testProofChecker(value)   -- Checked on entry at runtime
    -- testProofChecker(0) would stop compilation before main runs.
}
```

Parcel checks each precondition independently. A known false condition rejects the program at the call site, or at the declaration for a condition independent of arguments. A known true condition emits no runtime check. A condition the compiler cannot decide runs on entry, after evaluating each argument once. A failed runtime check panics before the function body runs. Conditions that mention `result` run before each normal return. Use a regular `incorrect` handler to provide a fallback value or a custom panic message.

Static evaluation covers owned `int` and `boolean` parameters, literals, parentheses, unary `!` and `-`, checked integer arithmetic (`+`, `-`, `*`, `/`, `%`), comparisons, boolean equality and short-circuit `&&` and `||`. Call arguments can use previously initialized `const` bindings whose values can be computed with these operations. Mutable bindings and results of function calls are treated as runtime inputs. Other valid contract expressions, such as floating-point comparisons, use runtime checks. Type errors and impure proof conditions remain compile errors.

`compile.assert(condition, "message")` is a standalone statement. It requires a constant boolean expression using the literal operations above. A false condition reports the supplied string literal. Parameters and local bindings are unavailable because the compiler evaluates these assertions during module resolution, including in unused functions and runtime branches. The test inclusion rules in [§18](#18-testing) apply.

## 9. Ownership and borrowing

Non-copyable values move on assignment and by-value argument passing. Primitive numeric types, booleans, characters, and eligible composites copy automatically.

```parcel
const first = string.new("Hello")
const second = first
-- first is now moved

declare inspect(value:ref string) {
    io.println(value)
}
declare increment(value:ref mut int) {
    value += 1
}
declare main() {
    const message = string.new("Hello")
    inspect(ref message)
    io.println(message)
    var count = 10
    increment(ref mut count)
}
```

Multiple shared references or one exclusive mutable reference are permitted, never both simultaneously. Use after move and returning references to local values are rejected. References auto-dereference where unambiguous. `move` explicitly transfers ownership; `.clone()` duplicates a value when supported. Owners are destroyed at scope exit, releasing resources.

```parcel
declare select<@a>(first:ref @a string, second:ref @a string):ref @a string {
    return first
}
```

A local borrow remains live while a reachable continuation can use it.
For a [borrowed closure](#signatures-on-borrowed-local-closures), this includes
calls through a moved binding, uses of copies and uses of references derived
from calls. At a branch join, protect loans needed on any continuing path.
A loop back edge counts as a continuation. A later iteration can therefore
keep a capture live after the last call in the loop body. Shared captures
exclude writes and moves. Exclusive captures also exclude independent reads.
Once the last use passes on a path, the source is available again.

### Bootstrap lifetime and rebinding rules

A bound `@a:@b` states that `@a` outlives or equals `@b`. Bounds compose transitively. A borrow can be shortened to a lifetime it outlives. Mutable access is invariant in the stored type. The bootstrap compiler rejects replacing reference fields through borrowed storage, which prevents writing a short-lived reference into a longer-lived object.

```parcel
declare type Entry<@a> { key:ref @a string; value:string }
declare entry<@a:@b,@b>(key:ref @a string):Entry<@b> {
    return Entry { key:ref key; value:"owned" }
}
```

A record supplies lifetime arguments positionally in signatures. Local lifetimes are inferred. With one input borrow, a result lifetime may be elided. Each borrowed result field must derive from an input permitted by its declared lifetime and mode. At a call, all such inputs remain protected through the field's last use. Separate lifetime parameters let unrelated fields expire independently. A reference to an entire record conservatively protects its matching input leaves. See [nested records](../examples/ownership_records.parcel).

Shared fields can be copied. Moving a record transfers its exclusive fields and owned strings. Cloning duplicates owned strings and preserves shared borrows. A record containing exclusive access cannot be cloned. Borrowed fields never release their targets.

```parcel
declare update() {
    var a = 1
    var b = 2
    var r = ref mut a
    r = ref mut b
    r += 1
}
```

A reference-valued right-hand side rebinds a mutable binding of the same mode and type. An owned right-hand side writes through an exclusive reference. The old loan stays live through any uses in the replacement expression. For example, `r = ref r` preserves the original target and requires it to be live when evaluating the right-hand side. Rebinding leaves existing child borrows attached to the original target. Branches and loops retain every possible target until last use. See [runtime rebinding](../examples/ownership_rebind.parcel).

## 10. Types and methods

```parcel
pub struct Vector2 {
    pub x:number
    pub y:number
}
impl Vector2 {
    declare pub length(ref self):number {
        return math.sqrt(self.x * self.x + self.y * self.y)
    }
}
var position = Vector2 { x: 10; y: 20 }
position.x = 30
```

A `struct` declares fields, with private visibility by default. Use `pub struct` to export the type and `pub` on each field that callers can initialize or read. Separate inherent `impl` blocks add constructors, associated functions, methods and destructors. Blocks can appear before or after their target in the same file. They share access to private fields and one method namespace. The optional `declare` prefix is accepted on structs and impls.

```parcel
struct Cell<T> { pub data:T }
impl<T> Cell<T> {
    declare pub take(self):T { return self.data }
}
```

Repeat the target's parameters in order on both the impl and the target. Bounds belong on the struct. The bootstrap rejects specialization, extra impl bounds, foreign targets and conflicting method names. A struct has the same ownership and layout rules as a class. Legacy `declare type` and `declare class` forms still accept inline methods and can also use separate impls.

## 11. Classes

```parcel
pub struct Counter {
    value:int = 0
}
impl Counter {
    declare pub new(start:int):Self {
        return Self { value: start }
    }
    declare pub increment(ref mut self) {
        self.value += 1
    }
    declare pub get(ref self):int {
        return self.value
    }
    declare drop(ref mut self) {
        -- Optional cleanup
    }
}
var counter = Counter.new(10)
counter.increment()
io.println(counter.get())
```

Classes support private fields, constructors and custom destructors. Neither classes nor types imply heap allocation. No inheritance; prefer composition and traits.

### Bootstrap destruction rules

The bootstrap compiler supports [constructors and methods](../examples/counter.parcel) on classes and value types. Class fields and methods are private to the declaring class by default. Use `pub` for external access, including explicit field initialization. Value-type fields retain their existing public visibility. Omitted fields use their declared scalar literals, evaluated in declaration order after explicit initializers. Use `Self {}` when all fields have defaults.

Write the receiver first in an impl, trait signature or inline method. The compiler infers `Self` from the enclosing type. Free functions and later parameters require explicit types.

| Shorthand | Explicit form | Effect |
|---|---|---|
| `ref self` | `self:ref Self` | Borrow for reading |
| `ref mut self` | `self:ref mut Self` | Borrow exclusively for mutation |
| `self` | `self:Self` | Take by value |

Use the explicit form for named lifetimes. Methods with a first parameter named `self` take a binding or field as receiver. A call borrows the receiver according to `ref Self` or `ref mut Self` before evaluating the other arguments. A by-value receiver follows ordinary copy and move rules. Call functions without a receiver through the type name. A constructor named `new` must return an owned instance and cannot take a receiver.

The [destructor](../tests/fixtures/classes.parcel) must be a private `declare drop(ref mut self)` returning void. Only the compiler invokes it. A class with custom cleanup requires owned fields. Initialize it as a whole. It moves as a unit even when all fields are numeric. Field reads, cloning and in-place updates are permitted. Partial moves are rejected.

On normal scope exit, process bindings in reverse declaration order. Invoke the enclosing destructor while its fields are intact, then clean up fields in reverse order. On replacement, evaluate the new value first and run the old instance's destructors before overwriting its storage. Discarded call results receive the same cleanup. Uninitialized and moved-out instances skip destruction. An abort or trap can bypass cleanup.

## 12. Enumerations

```parcel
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
```

Pattern matching must be exhaustive. The [native example](../examples/enums.parcel) constructs both unit and payload variants.

### Bootstrap enum rules

Declare at least one variant. Use `Direction.North` for a unit variant and `Shape.Rectangle(3, 4)` for a payload variant. Payload arguments follow declaration order. A unique variant name can omit its enum prefix when no local or function shadows it.

A `match` statement evaluates its input once. Each `case` names a variant of the input enum, optionally qualified, and binds its payload by position. Bindings are local to the arm. Use `_` to ignore one payload or `case _ {}` as a final catch-all. Duplicate, unreachable and missing cases are errors. Nested enums can be inspected with another match inside the arm.

Matching by value follows ordinary copy and move rules. If any variant contains an owned string, matching by value consumes the enum even if the active variant is empty. Use `match ref value` to inspect payloads or `match ref mut value` to update them in place. Matching a reference binding reborrows it.

The bootstrap representation stores an integer tag and separate slots for every variant. Only the active payload is accessible. Inactive string slots are null and require no allocation or cleanup. Payloads containing stored references or custom destructors are rejected. Recursive value layouts require indirection through a [box or list](#bootstrap-boxes-and-lists).

## 13. Traits and generics

```parcel
declare pub trait Printable {
    declare print(ref self)
}
struct Player {
    pub name:string
}
impl Printable for Player {
    declare print(ref self) {
        io.println(self.name)
    }
}
declare display<T:Printable>(value:ref T) {
    value.print()
}
```

Generics use monomorphization by default. See the [runnable example](../examples/generics.parcel) for trait dispatch, generic records and enum payloads.

### Bootstrap trait and generic rules

A trait lists required instance methods. Each signature starts with a by-value, shared or exclusive `Self` receiver. Write `impl Printable for Player` to implement a trait exactly once. Supply all and only the required methods in that block. Their visibility follows the trait. Inherent methods cannot fill missing requirements. Match receivers, argument types, borrow modes and results. Legacy class and type declarations can still list traits after a colon and supply public methods inline. Parameter names after `self` may differ. A matching method alone does not confer a trait.

Free functions, value types, classes and enums can declare type parameters. A parameter can require one trait, as in `T:Printable`. Methods inherit the enclosing type parameters. Write `ref T` or `ref mut T` to borrow a value. Lifetime and type parameters can share a list, as in `declare view<@a,T>(x:ref @a T):ref @a T { return x }`.

```parcel
declare type Pair<A,B> { first:A; second:B }
declare identity<T>(value:T):T { return value }
declare main() {
    const pair:Pair<int,string> = Pair { first:identity(42); second:identity<string>("Parcel") }
    const copy = identity(pair.first)
}
```

The compiler infers type arguments from arguments and fields, including nested applications. A local annotation or return type can supply the expected result. Use explicit arguments such as `identity<u8>(42)`, `Pair<int,string> { first:1; second:"one" }` or `Maybe<int>.Empty` when inference is ambiguous. Bare numeric arguments default to `int` or `f64`.

The compiler checks signatures and declared implementations up front. It checks generic bodies when specialized for a concrete set of type arguments. Each specialization uses ordinary method resolution, ownership, contract and cleanup rules. Dispatch is static. The bootstrap has no trait objects, default trait bodies, generic traits or independently generic methods. Trait signatures use elided lifetimes.

## 14. Control flow

```parcel
if score >= 90 {
    io.println("Excellent")
} else if score >= 70 {
    io.println("Good")
} else {
    io.println("Keep practicing")
}
for i in 0..10 { io.println(i) }
while count < 10 { count += 1 }
loop {
    if finished { break }
}
const maximum = if a > b { a } else { b }
```

`..` excludes the upper bound; `..=` includes it. `break` and `continue` control loops.

A loop over a value iterator calls `next()` until it returns `None`. Each `Some(value)` binds the loop variable for one iteration. A call expression in the iterator position runs once and supplies a temporary cursor. Mutable slice iterators instead bind an exclusive element reference using `advance()` and `current()`. Breaking and resuming a named cursor requests the following item, as does continuing. See [slice iteration](#slices-and-iterators).

## 15. Operators

- Arithmetic: `+ - * / %`
- Comparison: `== != < > <= >=`
- Logical: `&& || !`
- Bitwise: `& | ^ ~ << >>`
- Assignment: `= += -= *= /= %=`
- Range: `.. ..=`
- Error propagation: `?`
- Member access: `.`
- Conversion: `as`

Integer overflow is checked by default. Use `x.wrapping_add(y)`, `x.wrapping_sub(y)` or `x.wrapping_mul(y)` on integer bindings and fields to wrap at the declared width. Integer division truncates toward zero. Division and remainder trap on a zero divisor or signed minimum divided by negative one. Floating-point remainder uses `fmod`.

Bootstrap precedence from tightest to loosest is member access, calls and postfix `?`, unary `- ! ~`, `as`, multiplicative, additive, shifts, `&`, `^`, `|`, comparisons, `&&`, then `||`. Binary operators associate to the left. Logical operators short-circuit. A possible move on the right still counts at the join. Equality compares string contents and leaves ordinary string bindings available. Shift counts must be in `0..width`. Left shifts discard high bits and signed right shifts extend the sign.

`as` checks integer ranges and Unicode scalar validity at runtime. Floating-point conversions to integers truncate toward zero and trap on invalid results. Integer-to-float conversion can round. See [§16](#16-errors) for propagation with `?`.

```parcel
declare main() {
    const byte:u8 = 255
    const zero = byte.wrapping_add(1)
    const half:number = byte as number / 2
    const valid = zero == 0 && half == 127.5
}
```

## 16. Errors

```parcel
declare read_config():Result<string, IOError> {
    const file = fs.open("config.toml")?
    return Ok(file.read_all()?)
}
match read_config() {
    case Ok(content) { io.println(content) }
    case Err(error) { io.println(error.message()) }
}
```

Use typed errors instead of exceptions. `?` propagates errors. `panic()` handles unrecoverable failures; initially it may abort without unwinding.

### Bootstrap propagation rules

The [implicit prelude](../std/prelude.parcel) defines `Option<T>` with `Some(value)` and `None`, and `Result<T,E>` with `Ok(value)` and `Err(error)`. The spelling `none` also denotes `None`. Use these enums without an import. A binding annotation, function parameter or return type can supply the missing type arguments. Use an explicit constructor such as `Result<int,string>.Ok(42)` or `Option<int>.None` when context is insufficient.

```parcel
declare double(x:Option<int>):Option<int> {
    return Some(x? * 2)
}
declare checked(x:Result<int,string>):Result<boolean,string> {
    return Ok(x? > 0)
}
declare main() {
    const missing = double(none)
    const failure = checked(Err("missing input"))
}
```

Postfix `?` evaluates its operand once. For `Some` or `Ok`, evaluation continues with the owned payload. For `None` or `Err`, the enclosing function immediately returns the corresponding variant. The function must return the same enum family by value. The success type can change. A propagated error keeps its exact type and value. No implicit error conversion occurs.

Operands evaluate left to right. A short-circuited operand does not propagate. Each failure path performs normal return cleanup, including previously evaluated arguments and local owners. Use `match ref` to inspect a borrowed value. The existing [enum payload restrictions](#bootstrap-enum-rules) apply. The [native example](../examples/errors.parcel) demonstrates all four variants without the proposed filesystem library.

## 17. Modules

```parcel
@bake(math)
@bake(std.io)
@bake(std.fs)
@bake(math.{sqrt, PI})
@bake(std.collections as collections)
@bake(local.utils)
@bake(pkg.http)
```

Imports resolve at compile time without runtime execution.

### Bootstrap module rules

Place `@bake` directives before declarations. Each file has its own scope. Only `declare pub` exports functions, types, classes, enums and traits. Imported names stay local to the importer. Existing field and method visibility rules still apply.

| Import | Meaning |
|---|---|
| `@bake(utils)` | Load a sibling `utils.parcel` or `utils/` as `utils` |
| `@bake(local.tools.arithmetic)` | Resolve `tools/arithmetic.parcel` or `tools/arithmetic/` relative to this file |
| `@bake("../shared/math.parcel" as numbers)` | Load a file by path and use `numbers` as its namespace |
| `@bake("tools/")` | Import the folder as `tools` |
| `@bake(tools.arithmetic.{add as plus, subtract})` | Bring just `plus` and `subtract` into scope |
| `@bake(std.math as m)` | Use the bundled math module as `m` |

Dotted paths use the final component as the default namespace. For a quoted path, the default is the file stem or folder name. Choose an alias if it is not a valid identifier. When a file and folder share a name, use an explicit quoted path. The short name `math` falls back to `std.math` if no local module exists. Use `@bake(pkg.http)` to import the entry module of a direct dependency declared in [§24](#24-packages-and-cli).

A folder import loads its immediate `.parcel` files in sorted order, skipping the importing file. Import subfolders explicitly. A unique export is available as `tools.add` and as `tools.arithmetic.add`. If multiple files export `add`, use the file-qualified form. The compiler rejects duplicate bindings, empty folders and import cycles. It loads each canonical file once, including dependencies reached by several paths.

An executable requires `declare main()` in the entry file. A library with public declarations can be checked separately using `parcel check`. See the [dotted import](../examples/modules/main.parcel), the [multi-file program](../examples/modules/imports.parcel), its [message module](../examples/modules/message.parcel) and the [folder member that imports a sibling](../examples/modules/tools/scale.parcel).

## 18. Testing

Run the [test example](../examples/tests.parcel) with `parcel test examples/tests.parcel` from the repository root.

```parcel
declare add(a:int, b:int):int {
    return a + b
}

declare test {
    assert(add(2, 3) == 5)
}

declare test "addition works" {
    assert_eq(add(10, 20), 30)
    assert_ne(add(1, 2), 0)
}
```

A top-level `declare test` takes an optional string label and a block. Tests have no parameters or return value. They can use private declarations and imports from their file. The names `assert`, `assert_eq` and `assert_ne` default to the corresponding §19 functions inside test blocks. Explicit declarations and imports take precedence. The word `test` is contextual, so `declare test()` still defines an ordinary function.

The bootstrap runner discovers tests in the specified entry file in source order. With no file argument, project mode runs the entry and every `.parcel` file under `src/` and `tests/` separately, once per path. A suite needs no `main`. The runner compiles the suite once and launches a separate process for each test. It never calls the program's `main` automatically. A normal return passes. A panic, trap or unsuccessful exit fails that test and the runner continues. It reports each label or anonymous test's line number, then totals. Compilation errors and failed tests give a nonzero exit status. A file with no tests reports zero tests and succeeds if analysis succeeds.

`parcel check` checks the entry file's test bodies, including ownership rules. `parcel build` and `parcel run` parse test syntax and exclude the bodies from semantic analysis and native binaries.

## 19. Standard library

| Module | Purpose |
|---|---|
| std.core | Fundamental types and traits |
| std.io | Console and streams |
| std.bytes | Byte buffers and endian conversion |
| std.fs | Filesystem |
| std.path | Paths |
| std.math | Mathematics |
| std.mem | Memory operations |
| std.alloc | Allocation |
| std.collections | Lists, maps, sets, queues |
| std.string | UTF-8 manipulation |
| std.slice | Borrowed array and list ranges and iterators |
| std.fmt | Formatting |
| std.time | Time and durations |
| std.thread | Native threads |
| std.sync | Mutexes, atomics, channels |
| std.net | TCP and UDP |
| std.process | Processes |
| std.cli | Command-line arguments |
| std.env | Environment |
| std.os | OS interfaces |
| std.random | Random numbers |
| std.json | JSON |
| std.test | Testing utilities |
| std.ffi | Foreign interfaces |

The implicit prelude includes `Option`, `Result`, `List`, `Box` and fundamental traits. The standard library should eventually be primarily written in Parcel.

```parcel
const value = Box.new(42)
var items = List<int>.new()
var shared = Arc.new("Hello")
```

### Bootstrap standard library

The [runnable example](../examples/stdlib.parcel) uses these bundled modules. The larger table above describes the proposed library.

| Module | Available functions |
|---|---|
| [std.compile](#compile-time-checks) | `prevent`, `assert` |
| `std.io` | `println` for scalar values |
| [std.collections](../std/collections.parcel) | `Map`, `Set` |
| [std.cli](../std/cli.parcel) | `argv`, `args`, `parse` |
| [std.env](../std/env.parcel) | `get`, `current_dir` |
| [std.process](../std/process.parcel) | `id`, `parent_id`, `run`, `exit_with` |
| [std.time](../std/time.parcel) | `unix_ms`, `monotonic_ms`, `sleep_ms` |
| [std.json](#json) | `Value`, `parse`, `stringify` |
| [std.bytes](#byte-buffers-and-binary-io) | UTF-8 conversion and unsigned integer encoding |
| [std.net](#networking) | `resolve`, `TcpListener`, `TcpStream`, `UdpSocket`, `Datagram` |
| [std.fs](../std/fs.parcel) | `read_bytes`, `write_bytes`, `append_bytes`, `read_to_string`, `write`, `append`, `exists`, `create_dir`, `remove_dir`, `remove_file`, `move_file`, `canonical`, `kind`, `entries` |
| [std.path](../std/path.parcel) | `join`, `is_absolute`, `parent`, `file_name`, `extension` |
| [std.fmt](#string-interpolation-and-formatting) | `format`, `to_string` |
| [std.math](../std/math.parcel) | `min`, `max`, `clamp`, `abs`, `square`, `sqrt` |
| [std.string](../std/string.parcel) | `len`, `concat`, `copy`, `equals`, `is_empty`, `or_default` |
| [std.option](../std/option.parcel) | `is_some`, `is_none`, `unwrap_or` |
| [std.result](../std/result.parcel) | `is_ok`, `is_err`, `unwrap_or` |
| [std.test](../std/test.parcel) | `assert`, `assert_eq`, `assert_ne` |

Use `string.len(ref text)` for the UTF-8 byte count. `string.concat(ref a, ref b)` and `string.copy(ref a)` allocate independent strings. Option and Result predicates borrow their input. Both `unwrap_or` functions consume the enum and evaluate the fallback before the call. `math.sqrt` accepts a `number` and panics for negative inputs. Reversed clamp bounds and failed assertions also panic. Assertions are ordinary calls. See [§18](#18-testing) for their use in test blocks.

### Maps and sets

The [collection tests](../examples/collections_tests.parcel) exercise both types. Import them from `std.collections`.

```parcel
@bake(std.collections.{Map, Set})
@bake(std.option)
@bake(std.io)

declare main() {
    var scores = Map<string,int>.new()
    var seen = Set<string>.new()
    const name = "Ada"
    scores.insert(name.clone(), 42)
    seen.insert(name.clone())
    if seen.contains(ref name) {
        io.println(option.unwrap_or(scores.get(ref name), 0))
    }
}
```

Both types support `len()`, `is_empty()`, `clear()` and `remove(ref key)`. Removal returns whether an entry existed. Insertion takes ownership and returns true for a new key. A repeated `map.insert(key, value)` replaces the value. A repeated `set.insert(key)` leaves membership unchanged. Query membership with `map.contains_key(ref key)` or `set.contains(ref key)`. Map lookup returns an owned `Option<V>` with a deep copy on success.

Keys are equality-comparable scalars. All elements follow the [list restrictions](#bootstrap-boxes-and-lists). The bootstrap uses separate chaining and doubles the bucket count when the next insertion would exceed one entry per bucket on average. Lookup and removal take expected constant time and insertion takes amortized expected constant time, excluding key hashing, equality and copying costs. String keys hash by UTF-8 content. Hashing is deterministic and a collision chain can require a linear scan. Removal may change iteration order.

Use `map.keys()`, `map.values()`, `map.entries()` or `set.iter()` in a loop. These iterators borrow the collection and yield owned copies. Each entry has public `key` and `value` fields. `map.entry_at(i)` copies the entry at a zero-based position and panics outside the current range. `map.values_mut()` borrows exclusively and updates values in place. Structural changes must wait until the iterator’s last use. Keys stay immutable to preserve the index.

```parcel
@bake(std.collections.{Map})
@bake(std.io)

declare main() {
    var scores = Map<string,int>.new()
    scores.insert("Ada", 21)
    for score in scores.values_mut() { score *= 2 }
    for entry in scores.entries() { io.println(entry.value) }
}
```

Run the [lookup benchmark](../examples/collections_bench.parcel) with `parcel run --release examples/collections_bench.parcel` from the workspace root.

### System APIs

The [system tests](../examples/system_tests.parcel) exercise the [native adapter](../std/runtime/host.c) on 64-bit hosts. Build with `cargo build --locked` from the repository root. The CLI compiles for its current host. Set `CC` to a GCC-compatible compiler driver, such as GCC on Linux, Apple Clang on macOS or MinGW-w64 GCC on Windows. The driver must support relocatable linking with `-r`. On Windows set `CC=gcc` when only `gcc.exe` is on PATH. MSVC’s `cl.exe` is unsupported.

- `env.get(ref name)` copies a variable into `Option<string>`. Missing or invalid UTF-8 values give `None`. `env.current_dir()` returns `Result<string,string>`.
- `process.id()` and `process.parent_id()` return integer process IDs. `process.exit_with(status)` calls C exit immediately and skips Parcel cleanup.
- `process.run(ref path, ref args)` waits for an executable at the given path and returns `Result<int,string>`. Supply a `List<string>` without the executable name. Arguments pass literally with inherited environment and standard streams. There is no shell expansion or PATH search. On POSIX, execution failure yields status 127, indistinguishable from a program returning 127. On Windows, creation failure yields `Err` and argument quoting follows Microsoft C runtime rules. Creation or wait failures and signal termination yield `Err`.
- `time.unix_ms()` returns milliseconds since the Unix epoch. Use differences between `time.monotonic_ms()` readings for elapsed time. Clock failures panic. `time.sleep_ms(ms)` returns false for negative durations, interruption or failure. Windows rejects sleep durations of 4294967295 ms or more.

### Command-line arguments

Run the [greeting example](../examples/cli.parcel) with `parcel run examples/cli.parcel -- --greeting "Good morning" Ada`. The compiler passes all UTF-8 arguments after the first `--` to the program, including empty arguments and compiler flag names.

`cli.argv()` returns the complete argument list and `cli.args()` skips the program name. Both return `Result<List<string>,string>` with owned strings. Invalid UTF-8 or an unavailable process argument vector yields an error. Process argument capture supports glibc and macOS. Parsing a supplied list works independently of capture.

`cli.parse(ref items, ref flags, ref options)` accepts three string lists and returns `Result<cli.Parsed,string>`. Supply exact spellings such as `-v` and `--verbose`. Flags take no value. Options accept `--key=value` or the next argument, including negative numbers. A standalone `--` ends option parsing. A lone `-` is positional. Unknown names, missing values and values attached to flags return errors.

Read `parsed.positional` and `parsed.flags` in input order. Use `parsed.has("-v")` to check presence, `parsed.value("--tag")` for the last value as an option and `parsed.all("--tag")` for every value in order. See the [parser tests](../examples/cli_tests.parcel).

### JSON

The [JSON library](../std/json.parcel) reads and writes owned `json.Value` trees. Run the [native tests](../examples/json_tests.parcel) with `parcel test examples/json_tests.parcel`.

```parcel
@bake(std.json)
@bake(std.io)

declare main() {
    var record = json.object()
    record.insert("answer", json.integer(42))
    const source = json.stringify(ref record)
    match json.parse(ref source) {
        case Ok(value) { io.println(value.stringify()) }
        case Err(reason) { io.println(reason) }
    }
}
```

- `json.parse(ref source)` returns `Result<json.Value,string>`. It requires one complete JSON value, accepts JSON whitespace and rejects invalid escapes, unpaired UTF-16 surrogates, malformed numbers, trailing input and more than 128 nested containers. Errors report a byte position.
- `json.stringify(ref value)` and `value.stringify()` produce compact JSON. They preserve numeric spellings, member order and duplicate keys. Whitespace and string escapes can change.
- Construct values with `json.null()`, `json.bool_value(flag)`, `json.integer(n)`, `json.text(ref text)`, `json.array()` and `json.object()`. For decimals or large numbers, `json.number_value(ref source)` validates JSON number syntax and returns a result. Array `push(value)` and object `insert(key, value)` append owned values and panic on the wrong container kind.
- `kind()` returns `null`, `boolean`, `number`, `string`, `array` or `object` as a string. `len()` counts elements or members and returns zero for scalars. `at(index)`, `key_at(index)` and `get(ref key)` return optional owned copies. Indices start at zero. Object lookup returns the last matching value.
- `as_bool()`, `as_int()`, `number_text()`, `as_string()` and `string_bytes()` return results. Integer conversion requires signed 64-bit integer syntax. For an escaped NUL, use `string_bytes()` because Parcel strings cannot contain NUL.

### Byte buffers and binary I/O

An owned buffer is a `List<u8>`. Use `slice.view(ref data, start, end)` for a borrowed, half-open range. Finish using the view before modifying the list. The [byte helpers](../std/bytes.parcel) and [binary tests](../examples/bytes_tests.parcel) use the same representation.

```parcel
@bake(std.bytes)
@bake(std.fs)

declare save(path:ref string):Result<int,string> {
    var data:List<u8> = []
    bytes.push_u16_be(ref mut data, 258)
    data.push(0)
    return fs.write_bytes(ref path, ref data)
}
```

- `bytes.from_utf8(ref text)` copies the encoded bytes. `bytes.to_utf8(ref data)` returns `Result<string,string>` and rejects malformed UTF-8 and embedded NUL.
- `push_u16_be` appends two bytes, most significant first. `read_u16_be(ref data, offset)` returns `Result<u16,string>` and rejects negative offsets and incomplete values. Both families support `u16`, `u32` and `u64` with suffixes `_le` (little endian) and `_be` (big endian).
- `fs.read_bytes(ref path)` returns the whole file as `Result<List<u8>,string>`. `fs.write_bytes(ref path, ref data)` replaces the contents and `fs.append_bytes(ref path, ref data)` appends. Both create missing files and return the byte count as `Result<int,string>`.
- `stream.write_bytes(ref data)` and `socket.send_bytes_to(ref host, port, ref data)` return a boolean. `stream.read_exact_bytes(size)` and `socket.recv_bytes()` return `Result<List<u8>,string>`. The blocking behavior and size limits below apply. Binary operations preserve all byte values and empty datagrams.

### Networking

The [socket library](../std/net.parcel) uses the [native socket adapter](../std/runtime/net.c). Run the [loopback tests](../examples/net_tests.parcel) with `parcel test examples/net_tests.parcel` from the workspace root.

```parcel
@bake(std.net)
@bake(std.io)
declare main() {
    const host = "127.0.0.1"
    const server = net.TcpListener.bind(ref host, 0)
    if !server.is_open() { panic("cannot listen") }
    io.println(server.local_port())
}
```

- `net.resolve(ref host)` returns the first numeric address as `Result<string,string>`. Connect and bind also accept hostnames, IPv4 and IPv6 literals. Ports range from 0 through 65535. Bind to 0 to request an available port.
- `net.TcpListener.bind(ref host, port)`, `listener.accept()`, `net.TcpStream.connect(ref host, port)` and `net.UdpSocket.bind(ref host, port)` return owners. Check `is_open()` before use. Failure produces a closed owner because enum payloads cannot hold custom destructors. `local_port()` returns -1 on failure. Moving transfers responsibility for closing the socket. Cloning a socket or a record containing one is a compile error. The listener's raw handle is borrowed and must never be closed by the caller.
- `stream.write_all(ref text)` returns a boolean and may send a prefix on failure. `stream.read_exact(bytes)` blocks for the requested byte count, up to 16 MiB. Early EOF is an error. Choose a byte count ending on a UTF-8 boundary.
- `socket.send_to(ref host, port, ref text)` sends one datagram of at most 65507 bytes and returns a boolean. `socket.recv()` receives one datagram without its sender address. Both read APIs return `Result<string,string>` and reject embedded NUL and invalid UTF-8. Operations block by default.
- `stream.read_bytes(limit)` returns `Result<List<u8>,string>` after one receive, with 1 to `limit` bytes or an empty list at EOF. The limit must be 1 through 16777216. A chunk can split a UTF-8 character. Assemble complete messages before decoding.
- `socket.recv_from()` returns `Result<net.Datagram,string>`. Each packet owns its numeric sender address (`host`), sender port (`port`) and binary payload (`data`). An empty datagram still has a sender. Reply with `socket.send_bytes_to(ref packet.host, packet.port, ref packet.data)`.
- TCP streams and UDP sockets accept `set_read_timeout(ms)` and `set_write_timeout(ms)`. Both return a boolean. Zero disables the timeout. The range is 0 through 2147483647 milliseconds. Timeouts apply to individual operating system calls. They do not bound DNS resolution, connecting or a whole transfer. A read timeout returns `Err("socket read timed out")`. Exact reads can consume a prefix before failing. Writes return false on failure. On Windows, close the affected stream after a timeout because its state may be indeterminate.
- `listener.accept_timeout(ms)` waits up to the same maximum for a connection. Zero polls immediately. Timeout, an invalid duration or an accept failure returns a closed stream. Check `is_open()` before use.

### Files and paths

The [file example](../examples/files.parcel) reads the MVP source when run from the workspace root with `parcel run examples/files.parcel`. The [test suite](../examples/files_tests.parcel) covers path components and missing files.

```parcel
@bake(std.fs)
@bake(std.path)

declare load(dir:ref string, name:ref string):Result<string,string> {
    const source = path.join(ref dir, ref name)
    return fs.read_to_string(ref source)
}
```

On x86-64 Linux, both compilers use the [shared runtime](../std/runtime/host.c) to call the kernel directly for text and binary file I/O, existence checks, file and directory changes, metadata and directory enumeration. Reads continue through short transfers until EOF. Writes loop until complete or an error occurs. Interrupted transfers retry, and a close failure also produces an error. Canonicalization opens the target with `O_PATH`, reads its absolute name through `/proc/self/fd` and verifies its device and inode before closing the descriptor. It requires procfs and returns an empty string for missing targets, symlink loops or paths that exceed the 4096-byte kernel buffer. Other targets retain host file operations.

The standalone module loader uses three filesystem helpers. `fs.kind(ref name)` returns 1 for a file, 2 for a directory and 0 otherwise. `fs.canonical(ref name)` returns an absolute path or an empty string on failure. Windows normalizes the full path lexically and does not resolve junctions. `fs.entries(ref dir)` returns sorted entry names, potentially including `.` and `..`, or an empty list when the directory cannot be opened.

Both modules borrow each argument as `ref string`. Their string results are independent owners. All hosts recognize forward slashes. Windows also recognizes backslashes and drive roots such as `C:/`, and converts UTF-8 paths to UTF-16 for OS calls. UNC share roots and device paths have no special lexical handling. Relative file operations start at the process working directory.

- `path.join(base, child)` inserts a slash when needed. An absolute child replaces the base. An empty argument leaves the other path unchanged.
- `path.is_absolute(text)` checks for a leading separator or a Windows drive root on Windows. `path.parent(text)` and `path.file_name(text)` ignore trailing slashes. The parent of `/` is `/`. Missing components return `""`.
- `path.extension(text)` returns the suffix after the final dot in the file name. A leading dot alone does not introduce an extension. Path functions preserve literal `.` and `..` components and never access the filesystem.
- `fs.read_to_string(name)` returns `Result<string,string>`. The whole file must be valid UTF-8 without NUL bytes. Empty files produce an empty string.
- `fs.write(name, text)` creates or truncates a file. `fs.append(name, text)` creates or appends. Both return `Result<int,string>` with the byte count on success. A failed write can leave partial contents.
- `fs.create_dir(name)`, `fs.remove_dir(name)`, `fs.remove_file(name)` and `fs.move_file(src, dst)` return `Result<boolean,string>` with `Ok(true)` on success. Directory operations affect one level and removal requires an empty directory. Moves use native rename operations and can replace an existing file.
- `fs.exists(name)` returns a boolean. Missing and inaccessible paths can both produce false. Handle the operation's own error even after checking existence.

### String interpolation and formatting

Double-quoted strings accept scalar expressions inside braces. Expressions run once from left to right. Each field produces text before evaluation advances to the next field. A named string or string field stays available after formatting. Explicit moves and calls that take ownership follow [§9](#9-ownership-and-borrowing). The result is an owned UTF-8 string. Use a scalar field or a function returning a string to display a record.

```parcel
@bake(std.io)
@bake(std.fmt)

declare main() {
    const name = "Parcel"
    const count = 7
    io.println("Hello, {name}! Next is {count + 1}.")
    io.println(fmt.format("{} = {:04X}", name, count))
}
```

Use `{{` and `}}` for literal braces. String escapes include `\n`, `\r`, `\t`, `\"`, `\\`, `\{` and `\}`. The native string ABI uses a NUL terminator, so formatting the character `'\0'` produces the two visible characters `\0`. Quoted import paths and test labels do not interpolate.

Interpolation needs no import. With `@bake(std.fmt)`, `fmt.to_string(value)` formats a scalar with default settings. `fmt.format(template, ...)` requires a string literal. Each empty field in the template takes the next argument. Named expressions may appear between positional fields. The compiler rejects missing or unused arguments, incompatible styles and unbalanced braces.

After a colon, write an optional minimum width, an optional decimal precision preceded by a dot and an optional style letter. Width counts Unicode scalar values and is limited to 4096. Padding goes on the left. A leading zero requests numeric zero padding after any minus sign.

| Field | Meaning |
|---|---|
| `{name:12}` | Pad with spaces to at least 12 characters |
| `{count:04}` | Print 7 as `0007` |
| `{count:x}`, `{count:X}`, `{count:b}`, `{count:o}` | Hexadecimal, binary or octal with a separate minus sign for negatives |
| `{price:.2}`, `{price:8.2f}` | Fixed-point with two fractional digits |
| `{price:.3e}`, `{price:.3E}` | Scientific notation |

Integers default to decimal (`d`). Floats default to the same general format as `io.println`. Explicit `f`, `e` and `E` use six fractional digits unless a precision from 0 through 64 is supplied. See the [formatting example](../examples/format.parcel) and [test suite](../examples/format_tests.parcel).

### Bootstrap boxes and lists

The prelude supplies `Box<T>` and `List<T>`. A box owns one heap value. A list owns a growable buffer and starts empty with `List<T>.new()`. The compiler can infer the type argument to `Box.new(value)` from its argument. An expected list type turns a bracket literal into a list, including `[]`. Without that context, a bracket literal follows the fixed array rules in [§6](#6-types).

```parcel
declare main() {
    var boxed = Box.new(42)
    boxed.set(7)
    var items:List<int> = [1, 2, 3]
    items.push(boxed.into_inner())
    const first = ref mut items[0]
    first += 10
    items[1] = 5
    const last:Option<int> = items.pop()
}
```

| Operation | Box | List |
|---|---|---|
| Read an independent copy | `get()` | `get(i)` or `items[i]` |
| Borrow the element | `borrow()` | `borrow(i)` or `ref items[i]` |
| Borrow exclusively | `borrow_mut()` | `borrow_mut(i)` or `ref mut items[i]` |
| Replace and destroy the old element | `set(value)` | `set(i, value)` or `items[i] = value` |
| Transfer ownership out | `into_inner()` consumes the box | `pop()` returns `Some(value)` or `None` when empty |

Use `push(value)` to append, `len()` for the element count as an `int`, `is_empty()` to check for zero elements and `clear()` to destroy all elements while retaining capacity. List indices are zero-based `int` values. Negative and out-of-range indices abort at runtime. Subscripts on list bindings and fields use the same receiver borrowing and argument evaluation rules as the corresponding method calls. For compound updates or further projections, bind an element reference first.

Both containers move by default. Calling `.clone()` duplicates the contents recursively, as does reading an owned element with `get`. An element borrow protects the whole container through its last use, including against growth, replacement and destruction. Cleanup releases list elements in reverse order. Allocation failure aborts.

Elements can include owned strings, records, enums and nested containers. Heap indirection permits recursive values such as a boxed link in an enum. The bootstrap rejects elements containing stored references or custom destructors. Its private runtime layout uses one 16-byte slot per flattened leaf and is subject to change. See the [example](../examples/heap.parcel) and [native tests](../examples/heap_tests.parcel).

### Slices and iterators

Import [std.slice](../std/slice.parcel) for zero-based, half-open ranges of a fixed array `[T; N]` or a `List<T>`. Use `slice.view(ref items, start, end)` for shared access or `slice.view_mut(ref mut items, start, end)` for exclusive access. Both views borrow the original collection and support `len()` and `get(index)`. A mutable view also supports `set(index, value)`. Bounds must satisfy `0 <= start <= end <= length`, where length is `N` for an array or `items.len()` for a list. Invalid ranges and indices abort. The loan protects the whole collection until the last use of its view or derived iterator.

Use `slice.iter(ref items)` for the whole collection or `view.iter()` for a shared range. Array views and iterators retain the fixed length in their inferred types. They borrow the flattened array slots without allocating a list. Each `next()` returns an `Option<T>` and stays exhausted after reaching the end. Reading a value through a view or iterator has the same copy or deep-clone behavior as `List.get`. See the [native tests](../examples/view_tests.parcel).

```parcel
@bake(std.slice)
declare main() {
    const items:[int; 3] = [0, 20, 22]
    const window = slice.view(ref items, 1, 3)
    var total = 0
    for item in window.iter() { total += item }
}
```

Use `slice.iter_mut(ref mut items)` for exclusive iteration over a list or array, or `window.iter_mut()` on a mutable view. The loop binding is a mutable reference to the original element. Assignment replaces that element in place. The reference cannot escape the iteration or remain live across another advance. The collection is exclusively borrowed until the cursor's last use.

A mutable cursor uses `advance():boolean` and `current():ref mut T`. Each successful advance selects one element. Calling `current()` before the first successful advance or after exhaustion aborts. Exhaustion is permanent. A `for` loop advances before each iteration, including after `continue`. After `break`, another loop over the same named cursor resumes at the following element.

```parcel
@bake(std.slice)
declare main() {
    var numbers = [1, 2, 3, 4]
    for item in slice.iter_mut(ref mut numbers) { item *= 2 }
    if numbers[3] != 8 { panic("expected doubled values") }
}
```

## 20. FFI

The [native example](../examples/ffi.parcel) calls the system C library.

```parcel
extern "C" {
    declare puts(text: cstr) -> i32
}

declare main() {
    unsafe {
        puts(c"Hello from Parcel")
    }
}
```

Group signatures in `extern "C"` or use a single declaration such as `declare extern "C" puts(text:ptr<const u8>):i32`. A public import retains its original C symbol across module boundaries. The platform C ABI applies to fixed signatures. Supported scalar values are `i8`, `u8`, `i16`, `u16`, `i32`, `u32`, `i64` (`int`), `u64`, `isize`, `usize`, `f32`, `f64` and raw pointers, including `cstr` (`ptr<const u8>`). Use `i32` for a 32-bit C int. Omit the result for C void.

A C literal such as `c"Hello"` points to immutable NUL-terminated UTF-8 data valid for the entire program. Braces are literal. A Parcel `string` owns storage and cannot be passed as a C pointer. Foreign pointers carry no ownership or lifetime guarantees. Calls require a lexically enclosing `unsafe` block. The caller must verify the signature, pointer validity and foreign preconditions. Ordinary Parcel type and ownership checks still apply.

Use `parcel run main.parcel -L ./native -l sample` to search for libsample. The same repeatable options work with build and test. Checking alone does not resolve linker symbols. A flat record can cross the C boundary by value if every field is public, owned and a supported C scalar, and the record has no destructor. The field order must match a normally aligned C struct. Nested records, packed structs, unions and bitfields are unsupported.

For a variadic symbol, declare the complete argument list for the call shape and append `variadic(N)`, where N counts fixed parameters. At least one fixed and one trailing parameter are required. The host C compiler supplies default argument promotions and struct layout through an automatically generated wrapper. This path currently requires a GNU-compatible C compiler and relocatable linking. A format string must match the promoted arguments.

```parcel
declare extern "C" printf(format:cstr, value:i8):i32 variadic(1)
declare main() {
    unsafe { printf(c"%d\n", 42) }
}
```

Inside `unsafe`, `c_callback(adjust)` returns the address of a C ABI wrapper as a `usize`. The target must be a named Parcel free function with owned C scalar parameters and a scalar or void result. The address lasts for the program. The C side must use the matching function signature. The integer carries no signature information. Closures and methods cannot serve as targets. The [archive test](../tests/cli.rs) exercises both argument and result conversion.

### Raw pointers

Use `ptr<const T>` for reads and `ptr<mut T>` for reads and writes. The bootstrap accepts concrete integer and floating-point elements and one further level of pointer indirection. Each level has independent write permissions. For example, `ptr<mut cstr>` is a writable slot holding a read-only byte pointer. The [C output parameter example](../examples/ffi_out.parcel) reads the first unparsed byte after calling `strtol`. Owners, references and aggregates cannot be pointees. A raw pointer is a copyable address. Copying it neither clones nor frees its allocation. A `const` binding can hold a mutable pointer.

The [pointer example](../examples/pointers.parcel) allocates two adjacent 32-bit integers and prints `42`.

```parcel
@bake(std.io)

extern "C" {
    declare malloc(bytes: usize) -> ptr<mut i32>
    declare free(p: ptr<mut i32>)
}

declare main() {
    unsafe {
        const data = malloc(8)
        if data as usize == 0 { panic("allocation failed") }
        *data = 20
        *ptr_offset(data, 1) = 22
        const view = data as ptr<const i32>
        io.println(*view + *ptr_offset(view, 1))
        free(data)
    }
}
```

- `*p` reads one element and `*p = value` writes an element of the same type. Dereference binds before `as`. Use parentheses to cast an address before loading.
- `ptr_offset(p, n)` advances by `n` elements and preserves the pointer type. The count is a `usize`. Address arithmetic wraps at machine width and has no bounds checks.
- Casts between pointer types or between a pointer and `usize` preserve the address. A zero address can be written as `0 as usize as ptr<mut u8>`. Casting a pointer does not make read-only storage writable.
- Each operation above requires a lexical `unsafe` block. The caller must ensure that every access is live, aligned, in bounds and permitted, that reads observe initialized data and that a matching deallocator releases an allocation exactly once. The compiler does not track raw aliases or lifetimes. Keep ordinary Parcel references for checked borrowing.

### Runtime

The Rust bootstrap compiler embeds the Parcel runtime sources and compiles them in a separate scope into each program object. [Memory and strings](../std/memory.parcel), [heap storage](../std/storage.parcel), [output](../std/io.parcel), [formatting](../std/format.parcel), [decimal conversion](../std/decimal.parcel) and [wide arithmetic](../std/wide.parcel) share the same parser, type checks and MIR verification as user functions. See [filesystem operations](#files-and-paths) for target-specific file handling. Freestanding x86-64 Linux programs use the [entry assembly](../std/runtime/start.S) for byte copies, string operations, test index parsing and floating-point remainder. Hosted programs use the platform libraries. The [Rust allocation observer](../tests/fixtures/trace.rs) is linked only in cleanup tests.

Both compilers use the same private [allocator](../std/runtime/heap.c) for owned strings, boxes and lists. On x86-64 Linux it maps memory directly with `mmap`, pools small blocks in 64 KiB slabs and returns empty slabs and freed large mappings with `munmap`. Other targets use the host allocator. Standard library adapters allocate their transferable buffers on the Parcel heap. The private `take_utf8` operation copies the text into a traced string and releases the adapter buffer once. Explicit C allocations still require the matching C deallocator.

On x86-64 Linux, both compilers emit a private [output primitive](../bootstrap/codegen/output.rs) that calls the kernel directly for `io.println` and runtime diagnostic writes. It retries interrupted and short writes. Output is unbuffered and `println` does not report write errors. When mixing C stdio with Parcel output, flush buffered C output before calling `println` to preserve order. Other targets use the host `write` function. Explicit C imports still resolve through the platform ABI.

## 21. Compiler architecture

```mermaid
flowchart TD
    A[Source] --> B[Lexer: logos]
    B --> C[Parser and AST: chumsky]
    C --> D[HIR: resolution and types]
    D --> E[MIR: ownership, proofs, drops]
    E --> F[MIR optimization]
    F --> G[Cranelift IR]
    F --> K[LLVM IR]
    K --> H[Native object]
    G --> H
    H --> I[Platform linker]
    I --> J[Native executable]
```

Both backends lower checked MIR. Parcel handles ownership, generics and contracts before target code generation.

## 22. Dependencies

| Library | Purpose |
|---|---|
| logos | Lexical analysis |
| chumsky | Parsing and recovery |
| ariadne | Diagnostics |
| cranelift-codegen | Machine-code generation |
| cranelift-frontend | IR construction and SSA |
| cranelift-module | Module and symbol management |
| cranelift-object | Native object emission |
| cranelift-reader | Parse backend IR supplied through the C ABI |
| clap | CLI |
| target-lexicon | Target architecture management |
| thiserror | Structured errors |
| anyhow | Application-level errors |
| lasso | String interning |
| slotmap | Stable entity identifiers |
| indexmap | Ordered collections |
| petgraph | Dependency and control-flow graphs |
| bumpalo | Arena allocation |
| serde | Serialization |
| toml_edit | Manifest values and lock files |
| semver | Package versioning |
| insta | Snapshot tests |
| proptest | Property-based tests |
| criterion | Benchmarks |
| tracing | Instrumentation |
| gimli | DWARF debug information |

Additional proposed dependencies: `cranelift-native`, `object`, `rustc-hash`, and later `rayon`. An external platform linker is required to produce fully linked executables.

## 23. Repository structure

The [self-hosted compiler](../compiler/) is written in Parcel. The [Rust seed](../bootstrap/) builds its first generation and provides a library and a `parcel` executable with extra developer tooling. The [Cargo manifest](../Cargo.toml) at the repository root builds the seed. The native editor server has its own manifest and depends on the seed library. Paths below are relative to the repository root.

```text
.
├── Cargo.toml, Cargo.lock
├── compiler/            self-hosted compiler
│   ├── package.parcel
│   ├── cli/ drivers/ syntax/ semantic/ mir/
│   ├── codegen/ backend/ linker/ project/
│   └── tests/
├── bootstrap/           Rust seed compiler
│   ├── main.rs, lib.rs
│   ├── ast/ lexer/ parser/ hir/ mir/
│   └── codegen/ linker/ driver/ package/
├── std/                 standard library
│   └── runtime/         host C runtime
├── examples/
├── tests/
├── docs/
├── editors/vscode/
├── tools/bootstrap/ tools/distribution/
├── skills/
└── Dockerfile
```

## 24. Packages and CLI

Every package has a `package.parcel` manifest:

```text
-- Comments use the language's syntax.
package "hello" {
    version = "0.1.0"
    edition = "2026"
    entry = "src/main.parcel"

    dependencies {
        mathkit = { path = "../mathkit" }
        http = "1.0"
    }

    profile.dev {
        optimization = 0
        debug = true
    }

    profile.release {
        optimization = 2
        debug = false
    }
}
```

The header names the package. `version` and `entry` are required, and `edition`, if present, must be `"2026"`. The `entry` is any `.parcel` file inside the package other than `package.parcel`. Values are double-quoted strings, integers, `true`, `false` or a `{ key = "value" }` table. Strings accept the escapes `\"`, `\\`, `\n`, `\r` and `\t`. Put each field on its own line or separate them with `;`. Unknown fields and blocks are ignored. A `package.parcel` file is never a module, so folder imports, `test` and `fmt` skip it.

Both the self-hosted compiler and the Rust seed read this format and write the same `parcel.lock`.

Run `parcel new hello` or `parcel init` to scaffold an application. Add `--lib` to scaffold a library with a public entry module at `src/lib.parcel`, and `--entry path/to/file.parcel` to choose another entry point. Project names are ASCII identifiers. Generated names convert hyphens to underscores. Commit the generated `parcel.lock`. Build artifacts go under `target/dev/`, or `target/release/` with `--release`. Level 0 disables optimization and levels 1–3 select Cranelift speed optimization.

With no source argument, `fmt`, `check`, `build`, `run` and `test` find the nearest manifest from the working directory. `test` runs the entry and every `.parcel` file under `src/` and `tests/`. Explicit source arguments keep the single-file workflow. `clean` removes the two default package executables and their profile caches. Libraries are checked and compiled through importing applications.

Use `parcel add mathkit --path ../mathkit` for a local dependency. The saved path resolves relative to the manifest. Add `--version` to require a compatible version. Use `parcel remove mathkit` to remove it. Both commands edit the manifest in place and keep its comments. The declared name must match the package name. Cycles are errors. Import a direct dependency with `@bake(pkg.mathkit)`.

For `parcel add http --version 1.0`, set `PARCEL_REGISTRY` to a local directory containing unpacked packages such as `http/1.2.0/package.parcel`. Version strings use Cargo-style SemVer requirements. Each dependency keeps its compatible locked version or initially selects the highest matching version. A missing pinned version is an error. Local paths track live sources. No network registry, publishing or content verification is defined.

The installed, self-hosted `parcel` provides `new`, `init`, `add`, `remove`, `clean`, `fmt`, `check`, `build`, `run`, `test`, `doc`, `emit` and `bench`, with `--release`, `-g`, `-o`, `-L` and `-l`. It locates its standard library through `PARCEL_STDLIB`, which the installer's launcher sets.

`parcel fmt [source.parcel] [--check]` normalizes brace indentation, selected operator and delimiter spacing, and trailing whitespace. It preserves line breaks between statements, comments and string contents. Package mode visits the entry and sources under `src/` and `tests/` without updating the lockfile. Check mode reports differences without writing and exits unsuccessfully if any file needs formatting. Both compilers parse the source before formatting and verify changed output before writing.

### Incremental compilation

All three compilers cache persistent builds beside the executable in `.parcel-cache/`. The Rust seed resolves and parses imports on each invocation. The self-hosted compiler first validates a dependency manifest against the current package mappings, source contents, canonical paths, module folder entries and local candidates that can shadow bundled imports. When the source paths and contents, compiler, target, options, linker environment and executable digest match, the compiler skips semantic checks, code generation and linking. Self-hosted builds also track runtime sources and the loaded backend library. After an edit, both backends check the full program. Cranelift reuses unchanged functions and rebuilds relocations. LLVM partitions unoptimized builds into up to 16 objects and caches each by its bitcode, including debug metadata. A change in one partition can invalidate all functions in that partition. Optimized LLVM builds cache a single object to preserve whole-module optimization. Use `parcel clean` to remove package caches. Explicit native library options (`-L` or `-l`) disable reuse.

Use `-v` or `--verbose` for reuse counts or a fresh build message on stderr. Use `--no-incremental` to bypass the cache, for example after replacing a system linker or library in place. Remove the adjacent cache directory to clear standalone or custom output caches.

### Standalone native packages

The Rust seed built with `PARCEL_STANDALONE=1` embeds a runtime executable
for its host. The [linker](../bootstrap/linker/standalone.rs) resolves the
generated object against that runtime, fills separate executable and writable
regions, and records pointers to rebase on startup. Mach-O builds refresh
the template's ad hoc signature. Programs use the host OS libraries without
running a C compiler, assembler, external linker or signing command.

The template reserves 16 MiB for code and read-only data, 4 MiB for writable
data and space for 65,535 pointer fixups. These reservations also increase
the size of small executables. Linking other native libraries, importing
symbols outside the runtime or generating C aggregate or variadic shims
requires an explicit GCC-compatible `CC` driver. Setting `CC` selects that
external path even for ordinary builds. The self-hosted compiler continues
to use its own platform linker.

### Native debugging

In the dev profile, both compilers emit DWARF 4 function names and source lines by default for package builds and runs. Set `debug = true` or `false` in either profile to override its default. Explicit source builds and release builds default to no debug information. Use `-g` or `--debug` to enable it for an invocation. Optimizations may combine lines. On x86-64 Linux, use GDB’s `info locals` after initialization to inspect owned scalar parameters and local variables (integers up to 64 bits, characters as code points, booleans and floats). Locations are function-wide. Values outside a binding’s lifetime, during function entry or exit, and for shadowed names are unreliable. References, strings and aggregates have no debugger representation yet.

For example, from the repository root, run `parcel build -g examples/mvp.parcel -o mvp`, then `gdb ./mvp`. In GDB, use `break mvp.parcel:3`, `run`, `bt` and `continue` to stop in `add`, inspect the call stack and finish with output `35`.

### Documentation, inspection and benchmarking

These tools accept a source path or use the nearest package.

- `parcel doc [source.parcel] [-o api.html]` writes HTML beside the source by default. It lists exported declarations, their public methods and the entry point. Place `---` comment lines immediately above a declaration to document it. Package mode documents the entry file.
- `parcel emit [source.parcel] --kind ast|hir|mir|clif` prints the loaded syntax tree, resolved functions, checked MIR (default), or verified Cranelift IR before machine code generation. The LLVM build shows the shared CLIF-style input to its translator. Only the Cranelift builds run the Cranelift verifier. These diagnostic formats are unstable.
- `parcel bench [source.parcel] --release --iterations 10` builds once and times ten independent program runs by default. It reports mean and minimum elapsed milliseconds including process startup. It discards stdout, inherits stderr and stops on a failed run. Each run repeats any program side effects.

| Command | Purpose | Self-hosted |
|---|---|---|
| parcel new | Create project | yes |
| parcel init | Initialize project | yes |
| parcel build | Compile | yes |
| parcel run | Compile and execute | yes |
| parcel check | Analyze without codegen | yes |
| parcel test | Run tests | yes |
| parcel add | Add dependency | yes |
| parcel remove | Remove dependency | yes |
| parcel clean | Remove artifacts | yes |
| parcel bench | Run benchmarks | yes |
| parcel fmt | Format | yes |
| parcel doc | Generate documentation | yes |
| parcel emit | Inspect IR | yes |

## 25. Roadmap

1. Compiler foundation: lexer, parser, AST, diagnostics, CLI.
2. Native compilation: primitives, arithmetic, functions, control flow, linking.
3. Semantic analysis: HIR, resolution, inference, MIR, modules.
4. Memory safety: moves, borrowing, lifetimes, destruction.
5. Advanced features: types, classes, enums, traits, generics, contracts.
6. Standard library: allocation, collections, strings, filesystem, networking, FFI.
7. Tooling: packages, formatting, documentation, debugging, incremental compilation.
8. Self-hosting and bootstrap verification.

## 26. Self-hosting

See the [self-hosting roadmap](SELF_HOSTING.md) for the proposed implementation order and verification steps.

Stage 0: Rust compiler. Stage 1: Rust-based Parcel compiler. Stage 2: Parcel-based compiler. Stage 3: compile Parcel with itself. Stage 4: verify bootstrap. Initially retain Cranelift through a custom C ABI bridge rather than rewriting the backend.

The [compiler sources](../compiler/) contain the frontend in `syntax/` and `semantic/`, ownership checks and destruction in `mir/`, native lowering in `codegen/`, the Cranelift interface in `backend/` and host linking in `linker/`. The [compiler CLI](../compiler/cli/main.parcel) drives these stages. Component drivers live in `drivers/` and language suites in `tests/`.

The [Parcel lexer](../compiler/syntax/lexer.parcel) is the first standalone Stage 2 component. The Rust compiler still uses Logos. From the repository root, run the [token dumper](../compiler/drivers/main.parcel) and [lexer tests](../compiler/tests/lexer_tests.parcel) with a built compiler on PATH.

```sh
PARCEL_SOURCE=examples/mvp.parcel parcel run compiler/drivers/main.parcel
parcel test compiler/tests/lexer_tests.parcel
cargo test --test bootstrap_lexer
```

`lexer.lex(ref source)` takes a UTF-8 string without NUL and returns `Result<List<Token>,Token>`. Each token carries a kind name and a half-open byte range into the input. The dumper prints one `kind start end` line per token, or a single `Invalid` or `UnterminatedComment` line for the first error. Keep the original source to recover identifier and literal spellings. Contextual words such as `class` and `test` remain identifiers at this stage. The [comparison test](../tests/bootstrap_lexer.rs) checks kinds and byte ranges against the Rust lexer.

### Standalone parser

The [Parcel parser](../compiler/syntax/parser.parcel) consumes the Parcel lexer output. Run the [tree dumper](../compiler/drivers/parse.parcel), [native tests](../compiler/tests/parser_tests.parcel) and [Rust comparison](../tests/bootstrap_parser.rs) from the same directory.

```sh
PARCEL_SOURCE=examples/mvp.parcel parcel run compiler/drivers/parse.parcel
parcel test compiler/tests/parser_tests.parcel
cargo test --test bootstrap_parser
```

`parser.parse(ref source)` returns `Result<List<Node>,Diagnostic>`. The dumper prints each node as `kind start end first`, or reports the first error as `Error start end message`. The offsets select bytes in the original source, including for expressions inside interpolated strings. Retain the source to recover names, literals, modifiers and format specifications.

Nodes appear in postorder with the module last. A subtree rooted at index `i` occupies indices `first` through `i` inclusive. A leaf has `first == i`. To walk children from right to left, start at `i - 1` and step to each child's `first - 1` until outside the subtree. For example, `1 + 2 * 3` emits three number leaves followed by `Binary.Star` and `Binary.Plus`.

The parser limits nested blocks, expressions and types to 128 active levels combined and interpolation to 32 levels. The tree preserves source syntax before closure expansion and semantic checks. The Rust compiler continues to parse with Chumsky. The comparison checks acceptance and tree structure invariants, without requiring identical lowered representations.

### Standalone semantic analysis

From the repository root, use the [frontend driver](../compiler/drivers/check.parcel) to inspect the AST or resolve and check a module. The [native tests](../compiler/tests/semantic_tests.parcel) inspect declaration links and inferred types. The [comparison test](../tests/bootstrap_semantic.rs) checks lowering across the source corpus and compares selected programs with the Rust compiler.

```sh
PARCEL_AST_ONLY=1 PARCEL_SOURCE=examples/mvp.parcel parcel run compiler/drivers/check.parcel
PARCEL_SOURCE=examples/mvp.parcel parcel run compiler/drivers/check.parcel
parcel test compiler/tests/semantic_tests.parcel
cargo test --test bootstrap_semantic
```

[AST lowering](../compiler/syntax/ast.parcel) exposes `ast.lower(ref source)`. It removes grouping nodes, preserves child order and byte spans, and records names, literal spellings and normalized annotations. AST-only rows contain the node index, kind, start, end and child count.

[Semantic analysis](../compiler/semantic/semantic.parcel) exposes `semantic.check(ref source)`. It registers names and signatures before checking bodies. The returned module indexes `nodes`, `types`, `modes` and `targets` by AST node number. Checked rows contain the node index, kind, start, end, declaration index and type. A target of -1 means no linked source declaration. Statements can have an empty type. Both modes report the first diagnostic as `Error start end message` on standard output.

This stage covers §27, local inference, forward calls, records, methods, enums, arrays, tuples, contextual Option and Result constructors, propagation, contracts and definite initialization. It resolves the [standard modules used by the compiler](#standalone-standard-library-integration). Expression checking has a depth limit of 128. Reference modes are checked here. The standalone MIR pass below handles move and loan analysis.

### Standalone closures and function values

The [Parcel checker](../compiler/semantic/semantic.parcel) implements the [local closure rules](#local-closures) through checked MIR. The parser retains capture modes and byte spans. Each inferred closure has a distinct type. A capture links its source declaration to a slot in the closure environment. When only an inner closure reads an outer local, each intervening closure gets a slot. A parameter or local inside a closure can shadow an enclosing name.

The [MIR builder](../compiler/mir/mir.parcel) evaluates captures at construction and emits a separate entry for each body. Shared and exclusive captures use the same loan analysis as explicit borrows. A captured owner can be replaced through a mutable receiver but cannot be moved out. A reference returned by a local closure conservatively retains the receiver and borrowed arguments until its last use.

Named functions and converted closures share a table of possible targets per signature. The final component of a signature key is its result, so `fnmut<int,int>` represents `fn mut(int):int`. The checker uses every possible environment of that signature to decide whether a value can be copied. A `Dispatch` instruction borrows the receiver before evaluating arguments. Native tag layout and executable dispatch remain in the Rust backend.

```sh
parcel build compiler/drivers/check.parcel -o target/bootstrap-check
PARCEL_SOURCE=examples/function_tests.parcel PARCEL_DISPATCH=1 target/bootstrap-check
PARCEL_SOURCE=examples/closure_tests.parcel PARCEL_MIR=1 target/bootstrap-check
```

Dispatch rows contain the target index, signature key, body node, body kind and start and end byte offsets. These indices are local to one checked module and have no ABI significance.

### Standalone FFI and raw pointers

The [Parcel frontend](../compiler/semantic/semantic.parcel) checks [§20](#20-ffi) through MIR. Grouped and single C declarations lower to individual `Foreign` nodes. Each retains its original C identifier even when the module loader qualifies the declaration or an importer uses an alias. The [ABI checks](../compiler/semantic/ffi.parcel) cover scalar types, flat records with public scalar fields, fixed argument counts for variadic calls and named scalar callbacks.

The checker treats `cstr` and `ptr<const u8>` as the same type. It checks write permissions separately at each pointer level. Copying or comparing addresses for equality is safe. Loads, stores, offsets, address casts, foreign calls and callback conversion require a lexical `unsafe` block. An enclosing block does not authorize operations inside a closure body. Ordinary move and loan checks still run inside unsafe blocks.

```sh
parcel build compiler/drivers/check.parcel -o target/bootstrap-check
PARCEL_FFI=1 PARCEL_SOURCE=examples/ffi_out.parcel target/bootstrap-check
PARCEL_MIR=1 PARCEL_SOURCE=examples/pointers.parcel target/bootstrap-check
```

The [driver](../compiler/drivers/check.parcel) prints each import's declaration index, original symbol, fixed argument count (`-` for a nonvariadic function) and signature. MIR distinguishes `ForeignCall`, `CString`, `Callback`, `RawCast`, `Offset`, `RawLoad` and `RawStore`. A store evaluates the address once and leaves the pointer binding intact. The standalone checker does not resolve linker symbols, emit C wrappers or verify raw addresses at runtime.

### Standalone module resolution

Use `semantic.check_file(ref path)` for a program with imports. The [module loader](../compiler/semantic/modules.parcel) resolves [§17](#17-modules) local imports relative to each importing file. It visits dependencies before their importers, checks each canonical file once and merges their declarations into one indexed tree. A file exports only its own public declarations. Folder members can be qualified by file, and a unique export can also be used directly through the folder. The checker reports import cycles, duplicate bindings, missing or private exports and ambiguous names.

```sh
PARCEL_SOURCE=examples/modules/imports.parcel parcel run compiler/drivers/check.parcel
PARCEL_MIR=1 PARCEL_SOURCE=examples/modules/main.parcel parcel run compiler/drivers/check.parcel
```

The [driver](../compiler/drivers/check.parcel) uses this entry point for semantic and ownership checks. AST-only mode still reads just the specified file. Each linked node retains its source file and file-relative byte range. Internal names distinguish declarations from different files. Imported generic functions specialize in the same tree as their callers. The in-memory `semantic.check(ref source)` has no filesystem context and retains its single-file behavior.

### Standalone standard library integration

For file-based checking, the [loader](../compiler/semantic/modules.parcel) reads [bundled sources](../std/) from `std` when launched from the repository root. Set `PARCEL_STDLIB` to a trusted directory containing those files when running elsewhere. This setting selects compiler inputs independently of the file being checked.

The compiler imports `std.bytes`, `std.cli`, `std.env`, `std.fs` and `std.path` as Parcel source. As in Rust, `std.io.println` is a compiler intrinsic. The loader also checks `std.math`, `std.net`, `std.option`, `std.process`, `std.result`, `std.string`, `std.test` and `std.time` from source. Aliases and selective imports use the same public declarations as qualified calls.

The byte, filesystem and network modules share the private [byte copy routines](../std/byte_copy.parcel). They and the environment module use the [UTF-8 validator](../std/valid_text.parcel). Each helper is parsed with its own file and byte spans, then linked in its library's namespace. String intrinsics are available only in the designated library scopes. An ordinary local import of a file with the same name does not grant access to them.

From the repository root, build the [checker](../compiler/drivers/check.parcel) once and run it over its own sources. The driver emits MIR rows on success and an `Error` row on failure. The [comparison suite](../tests/bootstrap_semantic.rs) checks for valid MIR entries and edges on all three drivers and four test files.

```sh
parcel build compiler/drivers/check.parcel -o target/bootstrap-check
PARCEL_SOURCE=compiler/drivers/check.parcel PARCEL_MIR=1 target/bootstrap-check
cargo test --test bootstrap_semantic
```

The Parcel CLI resolves package dependencies itself ([§24](#24-packages-and-cli)). The standalone checker recognizes `std.compile.prevent` without evaluating compile-time proofs. The Parcel CLI supports the collection, JSON, slice and formatting suites. It checks loans before expanding guarded cleanup and emitting native code.

### Standalone specialization and trait bounds

The [Parcel semantic pass](../compiler/semantic/semantic.parcel) implements [§13](#13-traits-and-generics) within the standalone frontend. Run these commands from the repository root to inspect the [generic example](../examples/generics.parcel).

```sh
parcel build compiler/drivers/check.parcel -o target/bootstrap-check
PARCEL_SOURCE=examples/generics.parcel target/bootstrap-check
PARCEL_MIR=1 PARCEL_SOURCE=examples/generics.parcel target/bootstrap-check
parcel test compiler/tests/semantic_tests.parcel
cargo test --test bootstrap_semantic
```

[Type argument inference](../compiler/semantic/container.parcel) combines explicit arguments, parameter and field types, and expected results. It descends into nested applications, tuples and fixed arrays. The checker caches each specialization by source declaration and ordered concrete arguments before checking its body. A recursive call with the same arguments therefore resolves to the same declaration. A reachable record or class also specializes its methods, including separate implementation blocks. Generic enum payloads are substituted before checking matches.

[Traits](../compiler/semantic/traits.parcel) require a declared implementation. The checker validates requirements before specializing callers. It checks the receiver, argument and result types, reference modes and required visibility. A same-named inherent method cannot satisfy a missing implementation. Each call in a specialized body links directly to the selected concrete method.

The checked module retains source indices and spans. Generic function and method definitions appear as `Template` nodes. Each specialization has independent declaration links and type slots. When instances are appended the original root becomes `Source` and the final `Module` includes the generated declarations. In the example, the two calls to `identity` resolve to distinct functions for `int` and `string`. Only concrete bodies enter MIR. The checker reports runaway expansion at 64 levels or a specialization key larger than 16 KiB.

The check driver ends after MIR and ownership checking. The [compiler CLI](../compiler/cli/main.parcel) continues to native code. The §13 exclusions for generic traits, independently generic methods, trait objects and default trait bodies apply here too.

### Standalone MIR and ownership

From the repository root, build the [driver](../compiler/drivers/check.parcel) and select MIR output with `PARCEL_MIR`. Leave `PARCEL_AST_ONLY` unset. The [native tests](../compiler/tests/mir_tests.parcel) inspect graph edges, operand order and byte spans. The [comparison tests](../tests/bootstrap_semantic.rs) check agreement with Rust. The optional Python command also checks each modeled sequence against the standalone driver.

```sh
parcel build compiler/drivers/check.parcel -o target/bootstrap-check
PARCEL_SOURCE=examples/ownership.parcel PARCEL_MIR=1 target/bootstrap-check
parcel test compiler/tests/mir_tests.parcel
cargo test --test bootstrap_semantic
python3 tests/ownership_sequences.py target/debug/parcel --mir-driver target/bootstrap-check
```

[mir.lower(ref module)](../compiler/mir/mir.parcel) takes a checked semantic module and builds an ownership-oriented control-flow graph. Each row prints `pc kind site root holder next other`. Start at each `Entry` and follow instruction indices, since storage order differs from execution order. Branches have two successors. A missing index is -1. The site is an AST index for recovering types, operands and source spans. The root identifies the declaration being accessed. The in-memory path stores projections leaf first, with `*` for runtime indices. The holder identifies a loan's destination or the call using it.

[ownership.check(ref source)](../compiler/mir/ownership.parcel) returns the graph or the first diagnostic. To inspect a graph before checking it, call `mir.lower` and then `ownership.verify(ref module, ref graph)`. Moves invalidate overlapping places along reachable paths until reinitialization. Loan checking follows uses through branches, loop back edges, reborrows and reference rebinding. A later use keeps the loan live across an intervening conflict. The driver reports errors as `Error start end message` using half-open UTF-8 byte offsets.

[Lifetime analysis](../compiler/mir/lifetime.parcel) resolves named parameters and follows directional bounds transitively. For example, `@a:@b,@b:@c,@c` lets an input at `@a` supply a result at `@c`. An omitted result lifetime requires one input borrow. Record lifetime arguments substitute positionally through nested fields. Each borrowed result field keeps compatible inputs live through its last use. In [the nested example](../examples/ownership_records.parcel), updating `other` after reading `pair.right` is valid even though `pair.left.key` remains live. Moving that update before the read causes a conflict.

The standalone pass implements a subset of [§9](#9-ownership-and-borrowing). It tracks record fields through construction, assignment, copies, moves, clones and calls. References to whole records are conservative. Full receiver lifetime inference, executable destruction, cleanup on early exits and native code generation remain outside this pass.

### Borrowed containers in the standalone checker

The [Parcel checker](../compiler/semantic/semantic.parcel) infers type arguments for generic functions and records, including a mix of type and lifetime parameters. The [container type helpers](../compiler/semantic/container.parcel) distinguish owned, shared and exclusive payloads at each nesting level. The standalone checker also supports the element access operations in [§19](#bootstrap-boxes-and-lists). A reference obtained with `borrow`, `borrow_mut` or a list subscript protects the whole container until its last use.

As a standalone extension, `PARCEL_MIR=1` accepts stored references inside `Option`, `Result`, `List` and `Box`. The Rust compiler still rejects these payloads for native execution. To try the extension, save the following as a source file and use the [MIR driver](#standalone-mir-and-ownership).

```parcel
declare wrap<@a,T>(x:ref @a T):Option<ref @a T> {
    return Some(ref x)
}
declare main() {
    var x = 1
    const wrapped = wrap(ref x)
    match wrapped {
        case Some(value) {
            const copy = value
            x = 2
        }
        case None {}
    }
}
```

Moving `x = 2` before the read of `value` causes a borrow conflict. A match transfers the borrow into the corresponding arm. Propagation with `?` forwards the success payload or returns the error payload. Clearing a list or replacing a box releases stored loans, while previously extracted references retain their own loans. List elements share a conservative origin set, so replacing or popping one element can keep earlier loans live. Reborrow an existing exclusive binding with `ref mut` when storing it. See the [accepted and rejected cases](../compiler/tests/mir_tests.parcel).

## 27. MVP

```parcel
@bake(std.io)
declare add(a:int, b:int):int {
    return a + b
}
declare main() {
    const x = 10
    var y = 20
    y += 5
    io.println(add(x, y))
}
```

First produce a working native executable. Then implement ownership, composites and contracts. Do not claim memory safety before ownership checking is implemented.

## Proposed decisions and open questions

`number` is `f64`, `int` is `i64`, borrowing uses `ref`, declarations are private by default, generics are monomorphized, inheritance is excluded, and proofs initially use runtime contracts. These are proposed language design choices, not requirements of the selected libraries. A formal grammar, precise ABI, lifetime rules, a stable contract ABI and remote registry protocol remain to be specified.

### Standalone cleanup operations

The standalone graph distinguishes empty storage (`Reserve`) from a binding
that acquires a value (`Init`). A move transfers the selected projection.
A write installs a new value after the old projection's `DropLive`. At scope
exit the same operation precedes `Dead`. A return may encounter guards for
slots already released or never initialized. Only live projections participate,
and each guard consumes their liveness. `DropTemp` identifies a discarded
owned expression result by its source node. These are MIR semantics. The
[native emitter](../compiler/codegen/native.parcel) lowers them in the compiler CLI.

The [destruction plan](../compiler/mir/destruction.parcel) describes one level
at a time. An owner with a custom method calls it before releasing its
fields in reverse order. Borrowed storage stays with its owner. Recursive
containers request a child plan for each initialized element before freeing
the allocation. For an enum the caller supplies the active variant, and for
an erased callable it supplies the concrete environment type.

To inspect statically known actions, build the standalone checker and run
`PARCEL_SOURCE=tests/fixtures/classes.parcel PARCEL_MIR=1 PARCEL_CLEANUP=1 target/bootstrap-check`.
The extra rows precede the normal graph. Dynamic payload selection needs
a runtime tag and is omitted from this static listing.

For a reserved record, assigning a named field at any depth initializes that
field after evaluating the right-hand side. Reading a sibling still requires
its own initialization. All fields must be initialized before reading the
whole record. A continuing branch retains only fields initialized on every
incoming path. Loop-body assignments alone cannot establish initialization
after a loop that might run zero times. A class with a custom destructor
requires whole-value initialization.

At a join, a write of the whole record on one path and a write of a
subtree on the other guarantee initialization of that subtree. Field names
compare by complete path components. A move cannot cross a custom
destructor boundary, even when the class is nested in a larger record.

A selected match arm initializes its bound payload slots before entering
its body. The arm releases owned slots in reverse order after the body's
locals, including on loop jumps. Borrowed slots require no destruction.
The optional cleanup dump prints a `Projection` row in source order for
each projected operation.

### Direct LLVM backend

The [LLVM backend](../compiler/llvm/llvm.parcel) targets the x86-64 Linux
SysV ABI. It consumes the private instruction subset emitted by
[native lowering](../compiler/codegen/native.parcel). The syntax follows
CLIF conventions, including numbered blocks and SSA values. This is an
internal interface. The LLVM build does not load the Cranelift reader,
verifier or Rust bridge.

Parcel builds LLVM IR using LLVM-C. Block arguments become phi nodes.
Checked arithmetic uses overflow intrinsics and conditional traps.
The emitter checks division and conversion bounds before operations
that would otherwise produce poison. It verifies each module, optionally
runs LLVM's O2 pipeline and emits a position-independent native object.
The platform linker and runtime selection are shared with the default CLI.
LLVM debug builds use DIBuilder for source lines and scalar stack slots.
LLVM reuses [cached objects](#incremental-compilation) across builds.

### Native Cranelift bridge

The [C interface](../compiler/backend/bridge/parcel_clif.h) accepts native
signatures and complete textual Cranelift functions. Parcel constructs
blocks, block parameters, instructions and edges. For generated bodies,
`kc_define_native` accepts space-prefixed `fnN` and `gvN` operands with
module indices and no import declarations. The bridge assigns dense local
indices in first-use order and retains module indices in external names for
relocation. `kc_inspect` verifies and prints each expanded body without emitting machine code. `kc_define` continues to accept complete CLIF. The bridge uses the
Cranelift 0.121.2 reader and verifier, the host calling convention, PIC
and optional speed optimization. It has no dependency on the Rust Parcel
compiler. CLIF syntax is version-specific.

Each thread owns its handles. Declare imports and definitions before use.
The function and data indices returned by the bridge identify symbols in
CLIF namespaces u0 and u1 respectively. A data definition copies its input.
A caller must either release its module or emit it once. Emission consumes
the handle even on failure and requires a new output path. Copy error text
before another failing call. C pointers must be valid for the specified
length. The interface assumes trusted compiler-generated IR.

The [Parcel bindings](../compiler/backend/clif.parcel) copy strings to temporary
NUL-terminated Parcel heap buffers and release them after use. The [smoke driver](../compiler/drivers/bridge.parcel)
targets Linux x86-64. Its object calls puts and returns 35. Run
`bash tools/bootstrap/bridge.sh` in the workspace under the Docker shell.

### Standalone native object driver

The [object driver](../compiler/drivers/object.parcel) reads `PARCEL_SOURCE` and
`PARCEL_OBJECT`. It resolves and checks the source and verifies ownership
before inserting cleanup operations. The [native emitter](../compiler/codegen/native.parcel)
uses one Cranelift block per reachable MIR vertex. Its initial Linux x86-64
layout uses eight-byte slots assigned per body, with shared and exclusive
references represented as addresses. Integer add, subtract, multiply and
negation trap on signed overflow. Logical operators branch around the right
operand and copy its value only on the evaluating path.

Plain strings use owned NUL-terminated copies. Moves clear the source slot.
Guarded cleanup frees only live storage and resets the slot to zero. The
current emitter supports a subset of scalar functions, branches, loops,
references, calls and string operations. Unsupported instructions must be
diagnosed before object emission. This private layout is not a stable ABI.

Integer slots hold sign- or zero-extended values. Checked narrowing reduces
to the target width and traps if extending back would change the value.
Shift counts are checked against the declared width before the operation.
Character casts reject surrogate code points and values above U+10FFFF.
The output helper encodes a valid scalar as one to four UTF-8 bytes.

The standalone emitter stores IEEE binary32 and binary64 bit patterns in
integer slots. Arithmetic and comparisons unpack them into floating-point
registers. Both compilers convert decimal literals at compile time. The LLVM compiler uses `LLVMConstRealOfString` at the target precision. The Cranelift CLI
calls `kc_float_bits` in the Cranelift bridge to parse the magnitude
directly at the target precision, using the same Rust conversion as the seed.
Code generation rejects nonfinite magnitudes and emits the IEEE bits as an
integer constant. Unary negation preserves negative zero. Both compilers use the same [exact decimal conversion](../std/decimal.parcel)
for interpolation and `io.println`, with up to 7 significant digits for `f32`
and 15 for `number` by default. Floating-point remainder and some wide operations remain outside this native subset. Wide integers
use two words. Unsigned multiplication checks each addition and doubling.
Wide division, signed wide multiplication and wide float conversions are
currently rejected.

Records, fixed arrays and tuples use consecutive words. A list descriptor
holds its data address, length and capacity in elements. Boxes use the
same private representation with one live element. Aggregate return values
use caller-provided storage. A borrowed result returns an address directly.
Tags select disjoint variant or closure environment ranges. See the
[native comparisons](SELF_HOSTING.md#step-7-native-comparisons) for the
tested subset and the independent frontend comparison commands.

### Standalone host linker

The build driver checks the source, emits a fresh object into an adjacent
temporary directory and invokes the host C compiler with the runtime and
requested libraries. A successful link installs the executable by rename.
Output directories, .parcel paths and aliases of the input are rejected. A failed
link leaves the previous executable in place. The driver reports the host
exit status and inherits linker diagnostics.

On GNU/Linux x86-64, executables without foreign declarations or native
linker flags use a shared [process entry point](../std/runtime/start.S).
These programs link as static position-independent executables with
`-nostdlib -static-pie`. No ELF interpreter or shared library is required.
The entry point passes the kernel argument vector to the test dispatcher and exits
with the status returned by main via `exit_group`. Programs with C imports
or native libraries retain platform startup and shutdown so constructors,
buffered stdio and exit handlers work. This includes standard modules that declare host functions. The self-hosted linker looks for `start.S` and `heap.c` beside `host.c`.

### Standalone CLI on Linux

The self-hosted CLI supports single-file and package formatting as described in [§24](#24-packages-and-cli).

The CLI reports the failing source path, one-based line and Unicode scalar column, and a half-open byte range. It shows the first affected line and underlines the span, including a caret for an empty span at end of file. Imported modules use their own source locations.

| Code | Meaning | Suggested action |
|---|---|---|
| E0301 | Expression type mismatch | Check the expected and actual types. |
| E0382 | Use after move | Borrow at the earlier use if ownership must be retained. |
| E0502 | Conflicting borrow | End the earlier reference’s use before the conflicting access. |

The self-hosted CLI also highlights the original move or borrow when it is in the same file. The Rust seed uses Ariadne for its source excerpts. Comparison drivers retain the one-line diagnostic format.

The bootstrap CLI accepts `check`, `build`, `run` and `test` followed by
a source path. Build defaults to the source stem in the current directory.
Use `-o path` to choose another destination. Test selection is restricted to
the root file. Each test runs in a fresh process so that a failed assertion
does not prevent later tests from running. Any failed test makes the command
exit unsuccessfully.

### Native bootstrap verification

The Linux verification target uses the [standalone CLI](../compiler/cli/main.parcel)
as its entry point. A is compiled from that source by the Rust seed. Each
successor is a new native executable built from the same source tree by its
immediate predecessor. B, C and the additional rebuild D must compare byte
for byte on this target. The seed and A use different code generators, so
the comparison starts with B. See the [bootstrap procedure](SELF_HOSTING.md#isolated-bootstrap).
