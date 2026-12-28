# Bento

Bento is an experimental ahead-of-time compiler. The Rust bootstrap compiler implements the [§27 example](examples/mvp.b) from the [proposed language specification](docs/SPEC.md).

## Run the example

With Nix flakes enabled, run these commands from the repository root.

```sh
nix run . -- check examples/mvp.b
nix run . -- run examples/mvp.b
```

The second command compiles and runs the program, which prints `35`. To keep the native executable, use the packaged compiler directly.

```sh
nix build
./result/bin/bento build examples/mvp.b -o mvp
./mvp
```

Without `-o`, `build` writes the executable beside the source with the platform executable extension. The Nix package supplies a C compiler for linking the generated object and the runtime helpers. Set `CC` to override the compiler executable.

## Implemented subset

- A single source file with `declare main()`, functions with typed parameters, and owned or borrowed results. Omitted result types mean `void`.
- Nonnegative integer literals, local bindings with optional type annotations, `const`, `var`, assignment, checked signed 64-bit addition, and `+=`. Overflow traps at runtime.
- Calls, parentheses, and integer, boolean, or string printing via `io.println` with `@bake(std.io)`.
- Newline or semicolon statement separators and single-line or multiline comments.
- Boolean conditions, integer comparisons, `if` and `else`, `while`, `loop`, integer ranges in `for`, `break`, `continue`, and early returns.

## Ownership and borrowing

See the [ownership audit](docs/OWNERSHIP_AUDIT.md) for verified behavior, test evidence, and known gaps.

Run the [§9 example](examples/ownership.b) with `nix run . -- run examples/ownership.b`. The shared borrow leaves the message available to its owner. The mutable borrow lets `increment` update the caller's integer to `11`.

- Ordinary integer reads copy. Explicit `move` transfers even an integer, making its previous binding unavailable until reinitialized. Owned strings move on assignment, by-value calls, and return. Use `move message` for an explicit transfer or `message.clone()` for an independent copy.
- A call can take multiple shared references to a binding or one exclusive `ref mut` reference. Only mutable bindings can be borrowed exclusively. A borrow starts when its argument is evaluated and lasts through the call, including subsequent argument evaluation.
- `io.println(message)` reads the binding without consuming it. Printing `move message` consumes it. Overwriting an owned string releases its old value. Remaining owners are released in reverse declaration order when their block exits, including jumps and returns.
- Both `"Hello"` and `string.new("Hello")` currently allocate owned UTF-8 strings. The runtime uses NUL-terminated strings. Embedded NULs, escapes, and multiline literals are unsupported.

Run [the control-flow example](examples/ownership_flow.b) with `nix run . -- run examples/ownership_flow.b`. It selects a reference, moves individual record fields, initializes a result along both branches and cleans up temporary strings on loop exits.

- Typed locals may start uninitialized. Every path reaching a read must initialize the value. A `const` can be assigned once.
- A `declare type` record can contain owned fields, including nested records. Moving a field leaves its siblings available. Restore all moved fields before using the whole record.
- Stored references remain borrowed through their last reachable use. A returned reference must originate from an input. With one reference parameter, the compiler infers the lifetime. Use `@a` annotations to specify the relationship when several input lifetimes are possible.
- Assigning through a mutable reference writes the referent. Reference rebinding, reference fields, classes with custom destructors, and unwinding remain unsupported.

## Develop

```sh
nix develop
cargo run -- run examples/mvp.b
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

The compiler lives in [crates/bento-cli](crates/bento-cli). Logos and Chumsky produce a syntax tree. HIR resolves names and checks calls, assignments, and returns. MIR checks moves and borrows and emits instructions for local storage and cleanup. Cranelift emits a host object that the system C compiler driver links with [the runtime helper](runtime/io.c).
