# Keldro self-hosting roadmap

Step 4.5 adopts [Keldro](NAME.md). Run `bash bootstrap/tools/verify.sh` from the workspace after `cargo build --locked` to exercise the native suites, MVP, ownership model and checker.

**Current status** — The Keldro CLI checks, builds, runs and tests source files. It can rebuild itself with the external Cranelift bridge and host linker. Isolated verification passed on x86-64 Linux. B, C and D matched byte for byte.

The [bootstrap stages](SPEC.md#26-self-hosting) define the overall goal. The tables give a proposed implementation order. The [progress log](PROGRESS.md) records completed work and verification results.

## 1–5. Check the compiler's own source

| Step | Work | Completion check |
| --- | --- | --- |
| 1 | [Local module resolution](SPEC.md#standalone-module-resolution) — complete | The checker resolves local files, folders, aliases and selective imports. It rejects private imports and cycles. |
| 2 | [Closures and function values](SPEC.md#standalone-closures-and-function-values) — checked through MIR | Check captures, callable signatures and calls through function values. Reject invalid moves and overlapping borrows of captured data. |
| 3 | [FFI, pointers and unsafe blocks](SPEC.md#standalone-ffi-and-raw-pointers) — checked through MIR | Check foreign declarations and pointer operations. Reject unsafe operations outside an allowed block. |
| 4 | [Standard library integration](SPEC.md#standalone-standard-library-integration) — checked through MIR | Resolve and check the [bundled modules](../libraries/std/) the compiler imports. Track package dependency resolution separately. |
| 5 | [Destructors and automatic cleanup](SPEC.md#standalone-cleanup-operations) — checked through MIR | Generate cleanup for normal exits, returns, loop jumps and error propagation. Verify that each live owner is destroyed exactly once, including after partial moves. |

The [comparison suite](../tests/bootstrap_semantic.rs) checks the three drivers and four bootstrap test files separately. It also exercises standard library imports, private helpers, aliases and diagnostics. See the [standalone checker commands](SPEC.md#standalone-standard-library-integration) to reproduce the check.

For step 5, the [cleanup comparison](../tests/cleanup_paths.py) replays branches, field moves, replacement and both propagation edges against native destructor output. Also run the [independent ownership model](../tests/ownership_sequences.py). Checking the compiler's source is one part of bootstrap verification. Building the compiler with itself requires steps 6–10.

## 6–10. Build and verify a self-hosted compiler

| Step | Work | Completion check |
| --- | --- | --- |
| 6 | [Cranelift C ABI bridge](SPEC.md#native-cranelift-bridge) — verified on Linux x86-64 | Call Cranelift from Keldro through a small C interface and emit an object file for a simple function. |
| 7 | Native code generation — compiler dependencies verified on Linux x86-64 | Lower checked MIR to Cranelift IR, including calls, branches and cleanup. Exercise generated code with the existing native tests. |
| 8 | Linker integration — verified on Linux x86-64 | Link and run the [MVP](../examples/mvp.b) through the Keldro-written pipeline and verify that it prints `35`. |
| 9 | Compiler CLI — verified on Linux x86-64 | Support `check`, `build`, `run` and `test` from the Keldro-written driver. Automate building that driver with the Rust bootstrap compiler. |
| 10 | Self-compilation and bootstrap verification — verified on Linux x86-64 | Use the resulting compiler to build itself, then repeat the build and compare the results. |

### How to verify self-compilation

1. Build compiler A from the Keldro sources using the Rust bootstrap compiler.
2. Use A to compile the same sources into compiler B. This is the first self-compiled build.
3. Use B to produce compiler C with the same sources, target, dependencies and flags.
4. Run the same test suites with B and C. Compare their diagnostics and generated programs. Compare binaries byte for byte where builds are deterministic and investigate any differences.

The Cranelift bridge can remain a dependency throughout. The self-compilation test requires B to build C without invoking the Rust bootstrap compiler.

The step 5 comparison also checks field initialization and rejected
sibling reads. A conditional write followed by an unconditional read yields
a dead-slot diagnostic in Rust and an uninitialized-binding diagnostic in
Keldro. Both reject the program.

### Running the bridge smoke test

From the repository root, run `nix develop ./nix`, then `cd keldro` and
`bash bootstrap/tools/bridge.sh`. The script builds the shared library,
builds a Keldro driver with the Rust compiler and runs the driver to emit
a new object. The platform linker produces a program that prints
`bridge` and exits with 35. The bridge accepts CLIF and symbol definitions.
It never receives Keldro source or invokes the Rust compiler.

### Step 7 native comparisons

Run `bash bootstrap/tools/native.sh` from the workspace under the Nix shell.
The [harness](../bootstrap/tools/native.sh) builds the object driver once,
runs it on individual programs, links each fresh object with the host linker,
then compares stdout and success status against Rust-built references.
If Valgrind is on PATH, the harness checks each independently generated
program for invalid accesses and leaks. The driver itself does not launch
the Rust compiler. This harness still supplies the link step.

The numeric fixtures cover signed and unsigned widths, shifts, floating
arithmetic, conversions, booleans and Unicode output. The native harness
also compares terminating signals for invalid casts, overflow and shifts.

The host backend passes aggregates by address and reserves the first argument
for caller-owned return storage. [Layout](../bootstrap/codegen/layout.b)
enumerates members in declaration order. The emitter recursively expands
them into eight-byte words, including a trailing live flag for each custom
destructor. Moving a projection clears its entire range. Reverse cleanup
visits an enclosing flag before its members. A zero string pointer is empty.
These layouts are internal to generated Keldro code and do not define a C ABI.
The current limits are 64 nested levels and 4096 words per aggregate.

Runtime contracts use a candidate slot per invocation. Failed postconditions
discard owned candidates before entering the fallback handler. Native C calls
convert internal slots to the declared scalar register types. Callbacks share
one generated C wrapper per target. The [callback test](../tests/fixtures/native/callback.b)
passes a Keldro comparator to the host qsort. Variadic declarations are
currently rejected by this backend.

The native backend uses an integer tag and disjoint zero-initialized payload
ranges. Matching transfers selected bindings and clears their old storage.
The remaining subject is destroyed before the arm body, including discarded
payloads. Error propagation remaps the error range when the success type
changes. This representation favors explicit ownership over compactness.

Run `bash bootstrap/tools/frontend.sh` to compile the bootstrap lexer and
parser and checker through the Keldro-written object driver. This [comparison](../bootstrap/tools/frontend.sh)
links each fresh object with the C host runtime and compares complete token
or node dumps and checked MIR. Valgrind is optional. The Rust-built drivers
supply the expected output. They are independent reference programs.

Callable values use a body identifier and inline capture ranges. Each
signature has a closed set of targets. Dispatch checks the identifier
before passing the capture address to a closure. Mutable captures persist
across calls, and borrowed captures hold the original address. Stack frames
allocate slots only for nodes used in that body.

Run [the emitter comparison](../bootstrap/tools/object.sh) with
`bash bootstrap/tools/object.sh` to build a second object emitter and
compare native outputs and object bytes for three programs. This comparison
still uses an external linker harness.

### Step 8 host linking

Run `bash bootstrap/tools/linker.sh` from the workspace in the Nix shell.
The [build driver](../bootstrap/drivers/build.b) invokes the
[Keldro linker](../bootstrap/linker/linker.b) with a list of arguments.
On Linux x86-64, build and run it from the workspace as follows.

```sh
cargo build --locked -p keldro -p keldro-clif
export LD_LIBRARY_PATH="$PWD/target/debug${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export KELDRO_CC="$(command -v cc)"
target/debug/keldro build bootstrap/drivers/build.b -L target/debug -l keldro_clif -o target/link-driver
KELDRO_SOURCE=examples/mvp.b KELDRO_OUTPUT=target/link-mvp target/link-driver
target/link-mvp
```

Set KELDRO_RUNTIME to a host runtime source or object instead of the default
`libraries/host.c`. Set KELDRO_BRIDGE to the library directory for programs
using the CLIF bridge. KELDRO_CC must name the executable by path because
std.process.run uses execv. Other platforms remain unverified.

The [link-driver comparison](../bootstrap/tools/linker_self.sh) rebuilds
the environment-driven build driver twice and compares both executables
and their MVP outputs. Run `bash bootstrap/tools/linker_self.sh` in the
workspace. This preliminary comparison does not test the command-line
compiler or isolate the Rust toolchain.

### Step 9 command-line driver

From the workspace under Linux x86-64 in the Nix shell, run

```sh
bash bootstrap/tools/cli.sh
export KELDRO_CC="$(command -v cc)"
target/bootstrap/keldro check examples/mvp.b
target/bootstrap/keldro build examples/mvp.b -o target/mvp-cli
target/bootstrap/keldro run examples/mvp.b
target/bootstrap/keldro test examples/tests.b
bash bootstrap/tools/cli_check.sh
```

The driver reads NUL-delimited arguments from Linux procfs. The standalone
test runner builds one suite, then starts one child per test. Native library
arguments use separate `-L directory` and `-l name` pairs. Set KELDRO_STDLIB
and KELDRO_RUNTIME to absolute paths when running outside the workspace.

The CLI test matrix uses one command per file. Run this after building the
CLI and exporting the variables above.

```sh
bash bootstrap/tools/suites.sh target/bootstrap/keldro
```

The executable AST expands ordinary cursor loops through `next`. Mutable
cursors use `advance` and `current` so break and continue preserve cursor
position. Source-order AST dumps retain the original loop. Generic fields
holding loans occupy one pointer and never own the referent. The Linux
backend uses libc strfromd for float formatting. Other C libraries and
non-Linux argument acquisition remain unverified.

### Isolated bootstrap

Run from the repository root on x86-64 Linux with unprivileged user
namespaces available. Choose a new output directory for every build.

```sh
nix develop ./nix
cd keldro
bash bootstrap/tools/bootstrap.sh target/abc-01
```

The [build script](../bootstrap/tools/bootstrap.sh) snapshots the compiler
sources, bundled library, host runtime and fixtures. It builds the Rust seed
and bridge from the locked Cargo workspace. The seed builds A. Generation
A builds B, B builds C and C builds a fourth executable D to check that C
can rebuild the compiler. Each generation lives in its own directory under
the requested output root. The script records the seed hash, Git revision,
source and library hashes, Nix closure paths and compiler hashes.

[Isolation](../bootstrap/tools/isolated.sh) uses Bubblewrap with a private
PID namespace, a fresh temporary directory and a cleared environment.
The only compiler mounted is the current executable at `/compiler`.
Read-only mounts supply the source snapshot, one bridge shared library
and the Nix store closure for the C toolchain and shell utilities. The
workspace, Rust seed and prior output directories are outside the namespace.
The compiler always sees the same source paths and builds with
`build bootstrap/cli/main.b -L /lib -l keldro_clif -o /out/keldro`.
Only the new output directory persists. Tests also receive a localhost
hosts file and generated ownership cases. Local socket tests use host
networking.

The [comparison script](../bootstrap/tools/compare.sh) verifies the input
manifest and compiler hashes, compares B, C and D byte for byte, and
independently exercises B and C. Both must match the [ownership model](../tests/bootstrap_cases.py),
reject invalid programs with matching locations, preserve a nonzero exit
status, run a second test after an assertion failure, produce identical
ordinary binaries and output, and pass every suite. A fresh comparison
directory preserves each run. Repeat comparisons without rebuilding with

```sh
bash bootstrap/tools/compare.sh target/abc-01
```

A new compiler build must use a different output root. The fixed point
is scoped to the pinned host toolchain, flags, source snapshot and bridge.
Cross-platform binary identity is outside this check.

To check every bootstrap file as an independent root with both native
compilers, run the [tree checker](../bootstrap/tools/check_tree.sh).

```sh
bash bootstrap/tools/check_tree.sh target/abc-01 B
bash bootstrap/tools/check_tree.sh target/abc-01 C
```

For direct CLI use from the workspace after verification, supply the
absolute path to the host compiler.

```sh
export KELDRO_CC="$(command -v cc)"
target/abc-01/B/keldro run examples/mvp.b
target/abc-01/C/keldro test examples/tests.b
```

### Running the packaged compilers

On Linux the [packaging script](../bootstrap/tools/package.sh) adds an ELF
search path relative to the executable with patchelf. The CLI built by
cli.sh finds the bridge in `../debug`. Each bootstrap generation finds it
in `../lib`. Keep these directories together when copying artifacts.
Direct startup and checking need no LD_LIBRARY_PATH. Native linking still
needs a C compiler and runtime sources. On NixOS, use the workspace commands
above with KELDRO_CC set.

The build compares the original compiler outputs before packaging. Under
the chosen artifact root, `raw/compilers.sha256` records these original
files relative to `raw/`. The top-level `compilers.sha256` records the
launchable copies after packaging. Both sets require byte-identical B, C
and D. To audit the originals, run from the artifact root

```sh
(cd raw && sha256sum -c compilers.sha256)
sha256sum -c compilers.sha256
```
