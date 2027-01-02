# Parcel

Parcel is a statically typed, imperative systems language that compiles ahead of time to native code and uses ownership to manage memory without a garbage collector.

## Signature Example

```parcel
@bake(std.io)

declare inspect(value:ref string) {
    io.println(value)
}

declare main() {
    const message = string.new("Hello")
    inspect(ref message)
    const copy = message.clone()
    const second = move message
    io.println(copy)
    io.println(second)
}
```

In this excerpt from [ownership.parcel](examples/ownership.parcel), `inspect`
borrows the string. The caller can still clone it afterwards. Once the
caller moves the original into `second`, using `message` again is a compile error.

## Key Features

- Parcel infers local types. Use `const` for immutable bindings and `var` for mutable ones.
- The compiler checks moves, shared borrows (`ref`) and exclusive borrows (`ref mut`).
- [Contracts](examples/contracts.parcel) use `proof` for conditions and `incorrect` to handle failures.
- Parcel emits native objects through LLVM or Cranelift. The host C toolchain links them with Parcel’s [runtime](std/runtime/).

## Prerequisites & Build

### Build and test on x86-64 Linux

Use Git and Nix with flakes enabled. The [locked development shell](nix/flake.lock)
supplies the build tools. Versions checked with Nix 2.35.6+1 were Rust 1.100.1
(edition 2024), Cargo 1.100.0, GCC 16.2.0, Bash 5.3.20, GNU Binutils 2.46.1
and patchelf 0.19.3. These are tested versions. The repository specifies no
minimum Rust version.

With GitHub access to the repository, run the following commands. Stay in
the development shell for the quickstart.

```bash
git clone https://github.com/Night-And-Day-Software/bento.git
cd bento
nix develop ./nix
bash tools/bootstrap/cli.sh
export PATH="$PWD/target/bootstrap:$PATH"
export PARCEL_CC="$(command -v cc)"
parcel run examples/mvp.parcel
```

The last command prints `35`. On a fresh checkout the script builds the
[Rust seed](bootstrap/) and uses it to compile the [Parcel compiler](compiler/).
Later builds reuse the local compiler. Keep the binary, Cranelift bridge,
`BUILD` and `SHA256SUMS` together in `target/bootstrap/`.

See the [guide](docs/GUIDE.md) for prebuilt Linux packages and compiler tests.

### Build with LLVM on x86-64 Linux

From the same Nix shell, run

```bash
bash tools/bootstrap/cli.sh --llvm
export PARCEL_CC="$(command -v cc)"
target/llvm/parcel run examples/mvp.parcel
bash tools/bootstrap/llvm_check.sh
```

The [LLVM compiler](compiler/llvm/llvm.parcel) calls LLVM directly through
Parcel's C FFI. For a first build, use the Rust seed by default or run
`bash tools/bootstrap/cli.sh --llvm --from-release` to start from a pinned
Parcel binary. Subsequent builds use
`target/llvm/parcel` without Cargo, Rust or the Cranelift bridge. This build
supports `-g`, `--release` and [incremental builds](docs/SPEC.md#incremental-compilation). See the
[LLVM bootstrap instructions](docs/SELF_HOSTING.md#llvm-bootstrap).

## Quickstart

Create `hello.parcel` in the repository root.

```parcel
@bake(std.io)
declare main() {
    io.println("Hello, Parcel!")
}
```

Compile and run it in one step.

```bash
parcel run hello.parcel
```

Expected output

```text
Hello, Parcel!
```

## CLI Usage

The [self-hosted CLI](compiler/cli/main.parcel) accepts a source file or
uses the nearest package when the file is omitted.

| Command | Action |
| --- | --- |
| `parcel check hello.parcel` | Check types and ownership without linking. |
| `parcel build hello.parcel -o hello` | Write a native executable named `hello`. |
| `parcel run hello.parcel` | Compile and execute the program. |
| `parcel test examples/tests.parcel` | Run each `declare test` in the file in a separate process. |
| `parcel doc examples/counter.parcel -o api.html` | Generate HTML for public declarations and methods. |
| `parcel emit examples/mvp.parcel --kind mir` | Inspect checked ownership operations and control flow. |
| `parcel bench examples/mvp.parcel --release --iterations 10` | Build once and report mean and minimum time across ten runs. |
| `parcel fmt hello.parcel --check` | Check formatting. Omit `--check` to rewrite the file. |
| `parcel new hello` or `parcel init` | Create a package in a new directory or the current one. |
| `parcel add mathkit --path ../mathkit` or `parcel remove mathkit` | Edit [package dependencies](docs/GUIDE.md#packages). |
| `parcel clean` | Remove generated package outputs and caches. |

Use `parcel build --release` for an optimized package build, `-v` for
incremental build statistics, or `--no-incremental` to bypass the cache.

## Project Status

Parcel implements a subset of the [proposed v0.1 specification](docs/SPEC.md).

- [x] Lexer, parser, name resolution, type checking and ownership analysis
- [x] Native code generation and [reproducible self-hosting on x86-64 Linux](docs/SELF_HOSTING.md#isolated-bootstrap)
- [x] [DWARF function names and source lines](docs/SPEC.md#native-debugging) for GDB
- [x] [Standard library](std/) modules for collections, files, JSON and networking
- [ ] Full coverage of the [proposed standard library](docs/SPEC.md#19-standard-library)
- [ ] Formal grammar, finalized lifetime rules and a stable contract ABI

See the [progress log](docs/PROGRESS.md) for recent changes and test results.
