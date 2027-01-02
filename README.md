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

### Native downloads

Choose a [release](https://github.com/Night-And-Day-Software/bento/releases)
archive for your host. Verify the adjacent SHA-256 checksum, extract the
archive and add its `bin` directory to your PATH. Run `parcel --version`
and `parcel run examples/mvp.parcel` from the checkout to check your setup.

The following standalone packages include a native linker and runtime.
Ordinary builds and tests need no developer tools installed.

| Host | Archive |
| --- | --- |
| Linux x86-64 | `parcel-linux-x86_64-seed.tar.gz` |
| Linux ARM64 | `parcel-linux-arm64.tar.gz` |
| macOS Intel | `parcel-macos-x86_64.tar.gz` |
| macOS Apple silicon | `parcel-macos-arm64.tar.gz` |
| Windows x86-64 | `parcel-windows-x86_64.tar.gz` |

Each builds for its own host. The separate Linux x86-64 archive without
`-seed` contains the self-hosted compiler and requires a host C toolchain.
See [standalone linking](docs/SPEC.md#standalone-native-packages) for
capacity and FFI limits. To build a standalone archive from source, install
stable Rust and a host C compiler, then run `bash tools/distribution/portable.sh`
from the checkout (Git Bash and Visual Studio C++ Build Tools on Windows).
The archive and checksum appear in `target/dist/`.

### Build and test on x86-64 Linux

Install Git and Docker with Linux container support. The [development
image](Dockerfile) includes Rust, GCC, LLVM, Python and the test tools.
The [launcher](tools/docker.sh) builds the image, mounts the checkout at
`/workspace` and runs as your user. It targets Linux amd64 so other CPUs
need Docker's x86-64 emulation. Build artifacts and downloaded crates
persist under `target/`.

With GitHub access to the repository, run the following commands. Stay in
the development shell for the quickstart.

```bash
git clone https://github.com/Night-And-Day-Software/bento.git
cd bento
bash tools/docker.sh
bash tools/bootstrap/cli.sh
export PATH="$PWD/target/bootstrap:$PATH"
export PARCEL_CC="$(command -v cc)"
parcel run examples/mvp.parcel
```

The last command prints `35`. On a fresh checkout the script builds the
[Rust seed](bootstrap/) and uses it to compile the [Parcel compiler](compiler/).
Later builds reuse the local compiler. Keep the binary, Cranelift bridge,
`BUILD` and `SHA256SUMS` together in `target/bootstrap/`.

For a single command from the host, use `bash tools/docker.sh cargo test --workspace`.
To bootstrap from another checkout, set `PARCEL_SEED` on the host before
starting the launcher. It mounts the seed directory read-only at `/seed`.

See the [guide](docs/GUIDE.md) for prebuilt Linux packages and compiler tests.

### Build with LLVM on x86-64 Linux

From the same Docker shell, run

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
