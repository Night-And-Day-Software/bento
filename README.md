# Bento

Bento is an experimental ahead-of-time compiler. The Rust bootstrap compiler implements the [§27 example](bento/examples/mvp.b) from the [proposed language specification](bento/docs/SPEC.md).

## Run the example

With Nix flakes enabled, run these commands from the repository root.

```sh
nix develop ./nix#bento
bento check bento/examples/mvp.b
bento run bento/examples/mvp.b
```

The program prints `35`. Enter this shell once and keep running `bento` as you edit files. Nix builds or reuses the compiler on shell entry. Each subsequent invocation uses that same binary, even when you edit examples that are also compiler test inputs. Re-enter after changing compiler sources. Use `nix develop ./nix` for Rust compiler development.

Try `bento run bento/examples/compile.b` for [hybrid proofs and compile-time assertions](bento/docs/SPEC.md#compile-time-checks). To keep a compiler across shell sessions and save the native executable, run these commands from the repository root.

```sh
nix build ./nix
./result/bin/bento build bento/examples/mvp.b -o mvp
./mvp
```

Without `-o`, `build` writes the executable beside the source with the platform executable extension. The compiler builds [Bento output helpers](bento/libraries/std/io.b) with each program. Cargo compiles the [remaining native helpers](bento/libraries/std/io.rs) once and embeds its object file in Bento. Generated programs use libc for output and allocation and libm for floating-point remainder. The Nix package provides the platform linker driver. Set `CC` to override it. Building Bento programs requires no Rust toolchain.

## Projects and dependencies

```sh
bento new mathkit --lib
bento new demo
cd demo
bento add mathkit --path ../mathkit
```

Replace `src/main.b` with the following program.

```bento
@bake(pkg.mathkit)
@bake(std.io)

struct Answer { value:int }
impl Answer {
    declare pub new():Self { return Self { value: mathkit.answer() } }
    declare pub get(ref self):int { return self.value }
}
declare main() {
    const answer = Answer.new()
    io.println(answer.get())
}
```

Run `bento run` to print `42`. Use `bento test` for project tests and `bento build --release` for an optimized binary. See [package resolution](bento/docs/SPEC.md#24-packages-and-cli), [inherent impls](bento/examples/counter.b) and [trait impls](bento/examples/generics.b).

## Implemented subset

- An entry file with `declare main()`, imported modules, functions with typed parameters, and owned or borrowed results. Omitted result types mean `void`.
- Signed and unsigned integers from 8 to 128 bits, pointer-sized integers, `f32`, `f64`, `boolean`, Unicode `char`, and owned UTF-8 `string`. The aliases `int` and `number` mean `i64` and `f64`. Functions can declare `void` or `never` results.
- Local bindings with optional types, checked integer arithmetic, compound assignment, comparisons, short-circuit logic, bitwise operations, shifts and explicit `as` conversions. See [operator rules](bento/docs/SPEC.md#15-operators).
- Calls, parentheses, and scalar printing via `io.println` with `@bake(std.io)`.
- [Classes and methods](bento/examples/counter.b) with private members, `pub`, literal field defaults, constructors, `Self`, and automatic receiver borrowing. Run `nix run ./nix -- run bento/examples/counter.b` to print `11`.
- Newline or semicolon statement separators and single-line or multiline comments.
- Boolean conditions, integer comparisons, `if` and `else`, `while`, `loop`, integer ranges in `for`, `break`, `continue`, and early returns.

## Modules and standard library

Use `declare pub` to export a declaration from a Bento file. Put imports before declarations. Paths resolve relative to the file containing the import.

```bento
@bake(std.io)
@bake("message.b" as message)
@bake("tools")
@bake(local.tools.arithmetic.{add as plus})

declare main() {
    io.println(message.greeting())
    io.println(tools.double(plus(3, 4)))
}
```

This example uses the files in [examples/modules](bento/examples/modules). A folder exposes the public declarations of its immediate `.b` files. Use `tools.arithmetic.add` to specify a file explicitly. See [§17](bento/docs/SPEC.md#17-modules) for aliases and visibility.

```sh
nix run ./nix -- run bento/examples/modules/main.b
nix run ./nix -- run bento/examples/modules/imports.b
nix run ./nix -- run bento/examples/stdlib.b
```

The [standard library example](bento/examples/stdlib.b) uses math, UTF-8 strings, optional values, typed errors and assertions. See the [implemented functions](bento/docs/SPEC.md#bootstrap-standard-library).

## String interpolation and formatting

Write `"Hello, {name}!"` or `"Total {price * 2:.2}"` directly in a string. Import `@bake(std.fmt)` for positional fields such as `fmt.format("{} = {:04X}", name, count)`. See the [formatting rules](bento/docs/SPEC.md#string-interpolation-and-formatting) and [example](bento/examples/format.b).

## Boxes and growable lists

Use `Box.new(value)` to own a heap value or `List<int>.new()` to start an empty list. A typed literal such as `var items:List<int> = [1, 2, 3]` also creates a list. See [ownership and access rules](bento/docs/SPEC.md#bootstrap-boxes-and-lists).

```sh
nix run ./nix -- run bento/examples/heap.b
nix run ./nix -- test bento/examples/heap_tests.b
```

## Arrays and tuples

Run `nix run ./nix -- run bento/examples/aggregates.b` to sum a [fixed array and return a tuple](bento/examples/aggregates.b). Use `values[i]` to read or update an element and `summary.0` to access the first tuple field. See [§6](bento/docs/SPEC.md#bootstrap-arrays-tuples-and-indexing) for bounds and ownership rules.

## Enums and pattern matching

Run `nix run ./nix -- run bento/examples/enums.b` for [unit variants and typed payloads](bento/examples/enums.b). The compiler checks each match for exhaustiveness. Use `match ref` to inspect an owned value without consuming it.

## Traits and generics

Run `nix run ./nix -- run bento/examples/generics.b` to see a [trait-bound function, generic pair and enum](bento/examples/generics.b). It prints `Ada`, `42` and `Bento` on separate lines. The compiler specializes functions and types for concrete arguments and checks each specialization for ownership errors. See [§13](bento/docs/SPEC.md#13-traits-and-generics) for inference and implementation rules.

## Option, Result and propagation

`Option<T>` and `Result<T,E>` are available without imports. Use `?` to extract a success value or return early with `None` or `Err`. Run `nix run ./nix -- run bento/examples/errors.b` to exercise [both paths](bento/examples/errors.b). See [§16](bento/docs/SPEC.md#16-errors) for typing and cleanup rules.

## Mathematical contracts

[Contract checks](bento/examples/contracts.b) run on function entry and before normal returns. Conditions that mention `result` inspect the return value. A failed check runs `incorrect`, which must return or diverge. See [§8](bento/docs/SPEC.md#8-mathematical-contracts) for the exact rules.

```sh
nix run ./nix -- run bento/examples/contracts.b
```

The example prints `4.5`, `0` and `30` on separate lines.

## Running tests

Run `nix run ./nix -- test bento/examples/tests.b` to try the [test example](bento/examples/tests.b).

```bento
declare test "addition works" {
    assert_eq(2 + 3, 5)
}
```

Use `declare test { ... }` for an anonymous test. Each test runs in its own process. A failing test leaves later tests free to run and makes the command exit unsuccessfully. The runner discovers tests in the specified file, which can omit `main`. See [§18](bento/docs/SPEC.md#18-testing) for assertion names and production builds.

## Editor support

The [VS Code extension](bento/editor/README.md) includes syntax highlighting, interpolation, snippets and a bundled TypeScript language server with signature help. Set `bento.serverPath` to the native server for compiler diagnostics.

The [Bento language server](bento/editor/lsp/README.md) runs over stdio. It provides compiler diagnostics, completion, hover, go-to-definition and document symbols for `.b` files.

## Ownership and borrowing

See the [ownership audit](bento/docs/OWNERSHIP_AUDIT.md) for verified behavior, test evidence, and known gaps.

Run the [§9 example](bento/examples/ownership.b) with `nix run ./nix -- run bento/examples/ownership.b`. The shared borrow leaves the message available to its owner. The mutable borrow lets `increment` update the caller's integer to `11`.

- Ordinary reads of numbers, characters and booleans copy. Explicit `move` transfers even an integer, making its previous binding unavailable until reinitialized. Owned strings move on assignment, by-value calls, and return. Use `move message` for an explicit transfer or `message.clone()` for an independent copy.
- A call can take multiple shared references to a binding or one exclusive `ref mut` reference. Only mutable bindings can be borrowed exclusively. A borrow starts when its argument is evaluated and lasts through the call, including subsequent argument evaluation.
- `io.println(message)` reads the binding without consuming it. Printing `move message` consumes it. Overwriting an owned string releases its old value. Remaining owners are released in reverse declaration order when their block exits, including jumps and returns.
- Both `"Hello"` and `string.new("Hello")` currently allocate owned UTF-8 strings. The runtime uses NUL-terminated strings. Embedded NULs, escapes, and multiline literals are unsupported.

Run [the control-flow example](bento/examples/ownership_flow.b) with `nix run ./nix -- run bento/examples/ownership_flow.b`. It selects a reference, moves individual record fields, initializes a result along both branches and cleans up temporary strings on loop exits.

- Typed locals may start uninitialized. Every path reaching a read must initialize the value. A `const` can be assigned once.
- A `declare type` record can contain owned fields, including nested records. Moving a field leaves its siblings available. Restore all moved fields before using the whole record.
- Stored references remain borrowed through their last reachable use. A returned reference must originate from an input. With one reference parameter, the compiler infers the lifetime. Use `@a` annotations to specify the relationship when several input lifetimes are possible.
- [Mixed records](bento/examples/ownership_records.b) can hold both owned and borrowed fields. Each returned reference retains all possible origins allowed by its lifetime. Write `@a:@b` when `@a` must outlive `@b`.
- [Reference rebinding](bento/examples/ownership_rebind.b) uses `r = ref mut other` on a `var`. An ordinary assignment such as `r = 3` updates the target. A `const` reference can still mutate its target if it holds exclusive access.
- [Class destructors](bento/tests/fixtures/classes.b) run before field cleanup. Classes with custom destructors require owned fields and whole-instance initialization and moves. Cleanup covers normal exits. There is no unwinding.

## Develop

```sh
nix develop ./nix
cd bento
cargo run -- run examples/mvp.b
cargo fmt --all -- --check
rustfmt --edition 2024 --check libraries/std/io.rs libraries/std/trace.rs
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

The [CLI](bento/src/main.rs) handles arguments, diagnostics and execution. The [driver](bento/src/driver) coordinates the compiler stages.

| Module | Responsibility |
|---|---|
| [lexer](bento/src/lexer) | Logos tokens and source spans |
| [ast](bento/src/ast) | Syntax tree and shared source types |
| [parser](bento/src/parser) | Chumsky grammar and syntax diagnostics |
| [hir](bento/src/hir) | Name resolution, layout, typing and lifetime relationships |
| [mir](bento/src/mir) | Control flow, ownership verification and cleanup |
| [codegen](bento/src/codegen) | Verified MIR to native objects through Cranelift |
| [linker](bento/src/linker) | Host linking with the [runtime](bento/libraries/std/io.rs) |
