# Parcel self-hosting roadmap

The project is named [Parcel](NAME.md). Run `bash tools/bootstrap/verify.sh` from the workspace after `cargo build --locked` to exercise the native suites, MVP, ownership model and checker.

**Current status** — The Parcel CLI checks, builds, runs and tests source files and [packages](SPEC.md#24-packages-and-cli), including `new`, `init`, `add`, `remove` and `clean`. It can rebuild itself with the external Cranelift bridge and host linker. Isolated verification passed on x86-64 Linux. B, C and D matched byte for byte.

The [bootstrap stages](SPEC.md#26-self-hosting) define the overall goal. The tables give a proposed implementation order. The [progress log](PROGRESS.md) records completed work and verification results.

## 1–5. Check the compiler's own source

| Step | Work | Completion check |
| --- | --- | --- |
| 1 | [Local module resolution](SPEC.md#standalone-module-resolution) — complete | The checker resolves local files, folders, aliases and selective imports. It rejects private imports and cycles. |
| 2 | [Closures and function values](SPEC.md#standalone-closures-and-function-values) — checked through MIR | Check captures, callable signatures and calls through function values. Reject invalid moves and overlapping borrows of captured data. |
| 3 | [FFI, pointers and unsafe blocks](SPEC.md#standalone-ffi-and-raw-pointers) — checked through MIR | Check foreign declarations and pointer operations. Reject unsafe operations outside an allowed block. |
| 4 | [Standard library integration](SPEC.md#standalone-standard-library-integration) — checked through MIR | Resolve and check the [bundled modules](../std/) the compiler imports. Track package dependency resolution separately. |
| 5 | [Destructors and automatic cleanup](SPEC.md#standalone-cleanup-operations) — checked through MIR | Generate cleanup for normal exits, returns, loop jumps and error propagation. Verify that each live owner is destroyed exactly once, including after partial moves. |

The [comparison suite](../tests/bootstrap_semantic.rs) checks the three drivers and four bootstrap test files separately. It also exercises standard library imports, private helpers, aliases and diagnostics. See the [standalone checker commands](SPEC.md#standalone-standard-library-integration) to reproduce the check.

For step 5, the [cleanup comparison](../tests/cleanup_paths.py) replays branches, field moves, replacement and both propagation edges against native destructor output. Also run the [independent ownership model](../tests/ownership_sequences.py). Checking the compiler's source is one part of bootstrap verification. Building the compiler with itself requires steps 6–10.

## 6–10. Build and verify a self-hosted compiler

| Step | Work | Completion check |
| --- | --- | --- |
| 6 | [Cranelift C ABI bridge](SPEC.md#native-cranelift-bridge) — verified on Linux x86-64 | Call Cranelift from Parcel through a small C interface and emit an object file for a simple function. |
| 7 | Native code generation — compiler dependencies verified on Linux x86-64 | Lower checked MIR to Cranelift IR, including calls, branches and cleanup. Exercise generated code with the existing native tests. |
| 8 | Linker integration — verified on Linux x86-64 | Link and run the [MVP](../examples/mvp.parcel) through the Parcel-written pipeline and verify that it prints `35`. |
| 9 | Compiler CLI — verified on Linux x86-64 | Support `check`, `build`, `run` and `test` from the Parcel-written driver. Automate building that driver with the Rust bootstrap compiler. |
| 10 | Self-compilation and bootstrap verification — verified on Linux x86-64 | Use the resulting compiler to build itself, then repeat the build and compare the results. |

### How to verify self-compilation

1. Build compiler A from the Parcel sources using the Rust bootstrap compiler.
2. Use A to compile the same sources into compiler B. This is the first self-compiled build.
3. Use B to produce compiler C with the same sources, target, dependencies and flags.
4. Run the same test suites with B and C. Compare their diagnostics and generated programs. Compare binaries byte for byte where builds are deterministic and investigate any differences.

The Cranelift bridge can remain a dependency throughout. The self-compilation test requires B to build C without invoking the Rust bootstrap compiler.

The step 5 comparison also checks field initialization and rejected
sibling reads. A conditional write followed by an unconditional read yields
a dead-slot diagnostic in Rust and an uninitialized-binding diagnostic in
Parcel. Both reject the program.

### Running the bridge smoke test

From the repository root, run `bash tools/docker.sh`, then
`bash tools/bootstrap/bridge.sh`. The script builds the shared library,
builds a Parcel driver with the Rust compiler and runs the driver to emit
a new object. The platform linker produces a program that prints
`bridge` and exits with 35. The bridge accepts CLIF and symbol definitions.
It never receives Parcel source or invokes the Rust compiler.

### Step 7 native comparisons

Run `bash tools/bootstrap/native.sh` from the workspace under the Docker shell.
The [harness](../tools/bootstrap/native.sh) builds the object driver once,
runs it on individual programs, links each fresh object with the host linker,
then compares stdout and success status against Rust-built references.
If Valgrind is on PATH, the harness checks each independently generated
program for invalid accesses and leaks. The driver itself does not launch
the Rust compiler. This harness still supplies the link step.

The numeric fixtures cover signed and unsigned widths, shifts, floating
arithmetic, conversions, booleans and Unicode output. The native harness
also compares terminating signals for invalid casts, overflow and shifts.

The host backend passes aggregates by address and reserves the first argument
for caller-owned return storage. [Layout](../compiler/codegen/layout.parcel)
enumerates members in declaration order. The emitter recursively expands
them into eight-byte words, including a trailing live flag for each custom
destructor. Moving a projection clears its entire range. Reverse cleanup
visits an enclosing flag before its members. A zero string pointer is empty.
These layouts are internal to generated Parcel code and do not define a C ABI.
The current limits are 64 nested levels and 4096 words per aggregate.

Runtime contracts use a candidate slot per invocation. Failed postconditions
discard owned candidates before entering the fallback handler. Native C calls
convert internal slots to the declared scalar register types. Callbacks share
one generated C wrapper per target. The [callback test](../tests/fixtures/native/callback.parcel)
passes a Parcel comparator to the host qsort. Variadic declarations are
currently rejected by this backend.

The native backend uses an integer tag and disjoint zero-initialized payload
ranges. Matching transfers selected bindings and clears their old storage.
The remaining subject is destroyed before the arm body, including discarded
payloads. Error propagation remaps the error range when the success type
changes. This representation favors explicit ownership over compactness.

Run `bash tools/bootstrap/frontend.sh` to compile the bootstrap lexer and
parser and checker through the Parcel-written object driver. This [comparison](../tools/bootstrap/frontend.sh)
links each fresh object with the C host runtime and compares complete token
or node dumps and checked MIR. Valgrind is optional. The Rust-built drivers
supply the expected output. They are independent reference programs.

Callable values use a body identifier and inline capture ranges. Each
signature has a closed set of targets. Dispatch checks the identifier
before passing the capture address to a closure. Mutable captures persist
across calls, and borrowed captures hold the original address. Stack frames
allocate slots only for nodes used in that body.

Run [the emitter comparison](../tools/bootstrap/object.sh) with
`bash tools/bootstrap/object.sh` to build a second object emitter and
compare native outputs and object bytes for three programs. This comparison
still uses an external linker harness.

### Step 8 host linking

Run `bash tools/bootstrap/linker.sh` from the workspace in the Docker shell.
The [build driver](../compiler/drivers/build.parcel) invokes the
[Parcel linker](../compiler/linker/linker.parcel) with a list of arguments.
On Linux x86-64, build and run it from the workspace as follows.

```sh
cargo build --locked -p parcel -p parcel-clif
export LD_LIBRARY_PATH="$PWD/target/debug${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export PARCEL_CC="$(command -v cc)"
target/debug/parcel build compiler/drivers/build.parcel -L target/debug -l parcel_clif -o target/link-driver
PARCEL_SOURCE=examples/mvp.parcel PARCEL_OUTPUT=target/link-mvp target/link-driver
target/link-mvp
```

Set PARCEL_RUNTIME to a host runtime source or object instead of the default
`std/runtime/host.c`. Its source includes the adjacent [heap allocator](../std/runtime/heap.c). If linking standalone objects without the host adapter, link `std/runtime/heap.c` once. Set PARCEL_BRIDGE to the library directory for programs
using the CLIF bridge. PARCEL_CC must name the executable by path because
std.process.run uses execv. Other platforms remain unverified.

The [link-driver comparison](../tools/bootstrap/linker_self.sh) rebuilds
the environment-driven build driver twice and compares both executables
and their MVP outputs. Run `bash tools/bootstrap/linker_self.sh` in the
workspace. This preliminary comparison does not test the command-line
compiler or isolate the Rust toolchain.

### Step 9 command-line driver

From the workspace under Linux x86-64 in the Docker shell, run

```sh
bash tools/bootstrap/lint.sh
bash tools/bootstrap/cli.sh
export PARCEL_CC="$(command -v cc)"
target/bootstrap/parcel check examples/mvp.parcel
target/bootstrap/parcel build examples/mvp.parcel -o target/mvp-cli
target/bootstrap/parcel run examples/mvp.parcel
target/bootstrap/parcel test examples/tests.parcel
bash tools/bootstrap/cli_check.sh
```

The CLI build reuses the previous local compiler and records both versions
in `target/bootstrap/BUILD`. Use `--from-rust` for a fresh seed.
When upgrading from a compiler that predates the heap buffer transfer change,
`cli.sh` builds a temporary compiler with the C allocator so that the old
seed's calls to `free` remain valid. That compiler rebuilds the final binary
with the normal Parcel heap. The isolated
bootstrap below is a separate reproducibility audit.

The driver reads NUL-delimited arguments from Linux procfs. The standalone
test runner builds one suite, then starts one child per test. Native library
arguments use separate `-L directory` and `-l name` pairs. Set PARCEL_STDLIB
and PARCEL_RUNTIME to absolute paths when running outside the workspace.

The CLI test matrix uses one command per file. Run this after building the
CLI and exporting the variables above.

```sh
bash tools/bootstrap/suites.sh target/bootstrap/parcel
```

The executable AST expands ordinary cursor loops through `next`. Mutable
cursors use `advance` and `current` so break and continue preserve cursor
position. Source-order AST dumps retain the original loop. Generic fields
holding loans occupy one pointer and never own the referent. The Linux
backend compiles [decimal conversion](../std/decimal.parcel) in its own
scope for floating-point programs. The bridge converts float literals to IEEE bits
during compilation. On x86-64 GNU/Linux, programs without foreign declarations
or native linker flags use the standalone entry point and heap. The compiler
itself still uses the bridge and platform services. Other C libraries and non-Linux argument acquisition remain unverified.

### LLVM bootstrap

Use `bash tools/docker.sh` from the root on x86-64 Linux. The image
provides LLVM 19 and `llvm-config` on PATH. For a native build, install
`llvm-config` or set `PARCEL_LLVM_LIB` and `PARCEL_LLVM_INCLUDE` to matching
library and header directories. The compiler build uses a C++17 compiler and libstdc++ for the
[LLVM object cache](../compiler/llvm/cache.cpp). The tested library
is LLVM 23.1.7.

```sh
export PARCEL_CC="$(command -v cc)"
bash tools/bootstrap/cli.sh --llvm --from-rust
bash tools/bootstrap/cli.sh --llvm
bash tools/bootstrap/llvm_check.sh
bash tools/bootstrap/suites.sh target/llvm/parcel
```

The [native CI workflow](../.github/workflows/native.yml) runs one more LLVM
self-build and compares the two self-built executables byte for byte. It also
checks the artifact manifest and runs the ownership sequence model.

The first command after the export builds a compiler from the Rust seed.
The second build uses the local LLVM compiler. To start with an existing
LLVM compiler, set `PARCEL_SEED` to its absolute path and omit `--from-rust`.
The [build script](../tools/bootstrap/llvm.sh) stages Parcel sources in a
temporary directory, binding the shared backend module path to the LLVM
implementation. It checks the compiler's dynamic dependencies and runs
the MVP before replacing the binary. Keep `BUILD` and `SHA256SUMS` with it.

For a first build without compiling Rust or Cranelift, run
`bash tools/bootstrap/cli.sh --llvm --from-release`. The
[release bootstrap](../tools/bootstrap/from-release.sh) verifies the pinned
x86-64 Linux archive against its SHA-256 before extracting and executing it.
Set `PARCEL_BOOTSTRAP_ARCHIVE` to an existing archive to work offline.
This route trusts the released binary and its bundled Cranelift bridge.
It builds an intermediate LLVM compiler with the old allocator ABI, then
rebuilds with the current runtime. Later builds use `--llvm` alone.
Keep the Rust seed available for a source bootstrap independent of that binary.

The compiler requires the shared LLVM library at the configured path.
Generated programs do not require LLVM. Checked MIR and the native
instruction generator are shared. The LLVM compiler translates the
generator's CLIF-style instruction text in Parcel, with no Rust bridge.
Use `--release` for LLVM O2. See [incremental compilation](SPEC.md#incremental-compilation)
for cache invalidation and object reuse in dev and release builds. The isolated
Cranelift audit below and the distribution scripts still use the Rust bridge.

### Isolated bootstrap

Run from the repository root on x86-64 Linux with unprivileged user
namespaces available. This audit needs Bubblewrap and permission to create
nested namespaces. If the container runtime blocks them, use a Debian
trixie host with the [image dependencies](../Dockerfile) and skip the
launcher. Choose a new output directory for every build.

```sh
bash tools/docker.sh
bash tools/bootstrap/bootstrap.sh target/abc-01
```

The [build script](../tools/bootstrap/bootstrap.sh) snapshots the compiler
sources, bundled library, host runtime and fixtures. It builds the Rust seed
and bridge from the locked Cargo workspace. The seed builds A. Generation
A builds B, B builds C and C builds a fourth executable D to check that C
can rebuild the compiler. Each generation lives in its own directory under
the requested output root. The script records the seed hash, Git revision,
source and library hashes, Debian package versions, tool and compiler hashes.

[Isolation](../tools/bootstrap/isolated.sh) uses Bubblewrap with a private
PID namespace, a fresh temporary directory and a cleared environment.
The only compiler mounted is the current executable at `/compiler`.
Read-only mounts supply the source snapshot, one bridge shared library
and selected system executables, headers and libraries. The
workspace, Rust seed and prior output directories are outside the namespace.
The compiler always sees the same source paths and builds with
`build compiler/cli/main.parcel -L /bridge -l parcel_clif -o /out/parcel`.
Only the new output directory persists. Tests also receive a localhost
hosts file and generated ownership cases. Local socket tests use host
networking.

The [comparison script](../tools/bootstrap/compare.sh) verifies the input
manifest and compiler hashes, compares B, C and D byte for byte, and
independently exercises B and C. Both must match the [ownership model](../tests/bootstrap_cases.py),
reject invalid programs with matching locations, preserve a nonzero exit
status, run a second test after an assertion failure, produce identical
ordinary binaries and output, and pass every suite. A fresh comparison
directory preserves each run. Repeat comparisons without rebuilding with

```sh
bash tools/bootstrap/compare.sh target/abc-01
```

A new compiler build must use a different output root. The fixed point
is scoped to the pinned host toolchain, flags, source snapshot and bridge.
Cross-platform binary identity is outside this check.

To check every bootstrap file as an independent root with both native
compilers, run the [tree checker](../tools/bootstrap/check_tree.sh).

```sh
bash tools/bootstrap/check_tree.sh target/abc-01 B
bash tools/bootstrap/check_tree.sh target/abc-01 C
```

For direct CLI use from the workspace after verification, supply the
absolute path to the host compiler.

```sh
export PARCEL_CC="$(command -v cc)"
target/abc-01/B/parcel run examples/mvp.parcel
target/abc-01/C/parcel test examples/tests.parcel
```

### Running the packaged compilers

On Linux the [packaging script](../tools/bootstrap/package.sh) adds an ELF
search path relative to the executable with patchelf. The CLI built by
cli.sh finds the bridge beside the executable. Each bootstrap generation finds it
in `../lib`. Keep these directories together when copying artifacts.
Direct startup and checking need no LD_LIBRARY_PATH. Native linking still
needs a C compiler and runtime sources. Use the workspace commands
above with PARCEL_CC set.

The build compares the original compiler outputs before packaging. Under
the chosen artifact root, `raw/compilers.sha256` records these original
files relative to `raw/`. The top-level `compilers.sha256` records the
launchable copies after packaging. Both sets require byte-identical B, C
and D. To audit the originals, run from the artifact root

```sh
(cd raw && sha256sum -c compilers.sha256)
sha256sum -c compilers.sha256
```

## Profiling the compiler

On x86-64 Linux, run the [benchmark](../tools/bootstrap/profile.sh) from
the workspace root inside `bash tools/docker.sh` after building the CLI.
It times a check and an uncached self-build, then verifies that the new
compiler runs the §27 example and prints `35`. To compare revisions,
pass both compiler paths as arguments. Keep each compiler beside its
bridge and use compatible bridge versions. Repeat with the order reversed
on an idle machine to check for timing variation.

```sh
bash tools/bootstrap/profile.sh
target/debug/parcel build compiler/drivers/profile.parcel -o target/profile-compiler
target/profile-compiler
PARCEL_SOURCE=examples/ownership.parcel target/profile-compiler
```

The [phase driver](../compiler/drivers/profile.parcel) requires a built
Rust seed for the commands above. It defaults to the CLI entry point and
reports elapsed milliseconds for loading, semantic analysis, MIR lowering,
ownership verification and cleanup. Use a standalone source with local
or standard library imports. The driver includes test bodies and stops
before code generation. It measures one lowering pass per invocation.
