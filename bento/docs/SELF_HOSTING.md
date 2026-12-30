# Bento self-hosting roadmap

**Next milestone** — Run the Bento-written frontend over [its own source tree](../bootstrap/). It should parse every file, resolve imports, check types and verify ownership without handing any of those steps back to the Rust compiler.

The [bootstrap stages](SPEC.md#26-self-hosting) define the overall goal. The tables give a proposed implementation order. The [progress log](PROGRESS.md) records completed work and verification results.

## 1–5. Check the compiler's own source

| Step | Work | Completion check |
| --- | --- | --- |
| 1 | [Local module resolution](SPEC.md#standalone-module-resolution) — complete | The checker resolves local files, folders, aliases and selective imports. It rejects private imports and cycles. |
| 2 | [Closures and function values](SPEC.md#standalone-closures-and-function-values) — checked through MIR | Check captures, callable signatures and calls through function values. Reject invalid moves and overlapping borrows of captured data. |
| 3 | [FFI, pointers and unsafe blocks](SPEC.md#standalone-ffi-and-raw-pointers) — checked through MIR | Check foreign declarations and pointer operations. Reject unsafe operations outside an allowed block. |
| 4 | Standard library integration | Resolve and check the [bundled modules](../libraries/std/) the compiler imports. Track package dependency resolution separately. |
| 5 | Destructors and automatic cleanup | Generate cleanup for normal exits, returns, loop jumps and error propagation. Verify that each live owner is destroyed exactly once, including after partial moves. |

The next implementation step is [standard library integration](SPEC.md#19-standard-library). All three drivers and four bootstrap test files currently stop at `std.bytes`. The [closure](../examples/closure_tests.b) and [function-value](../examples/function_tests.b) suites exercise step 2. The [comparison test](../tests/bootstrap_semantic.rs) checks both steps against Rust, including the [C import](../examples/ffi.b), [output parameter](../examples/ffi_out.b) and [pointer](../examples/pointers.b) examples and rejected programs. Native execution still uses Rust.

Use the [checker driver](../bootstrap/drivers/check.b) as the first entry point, then check the remaining drivers and test files separately. Record any unsupported syntax, missing imports or differences from the Rust compiler as regression cases.

## 6–10. Build and verify a self-hosted compiler

| Step | Work | Completion check |
| --- | --- | --- |
| 6 | Cranelift C ABI bridge | Call Cranelift from Bento through a small C interface and emit an object file for a simple function. |
| 7 | Native code generation | Lower checked MIR to Cranelift IR, including calls, branches and cleanup. Exercise generated code with the existing native tests. |
| 8 | Linker integration | Link and run the [MVP](../examples/mvp.b) through the Bento-written pipeline and verify that it prints `35`. |
| 9 | Compiler CLI | Support `check`, `build`, `run` and `test` from the Bento-written driver. Automate building that driver with the Rust bootstrap compiler. |
| 10 | Self-compilation and bootstrap verification | Use the resulting compiler to build itself, then repeat the build and compare the results. |

### How to verify self-compilation

1. Build compiler A from the Bento sources using the Rust bootstrap compiler.
2. Use A to compile the same sources into compiler B. This is the first self-compiled build.
3. Use B to produce compiler C with the same sources, target, dependencies and flags.
4. Run the same test suites with B and C. Compare their diagnostics and generated programs. Compare binaries byte for byte where builds are deterministic and investigate any differences.

The Cranelift bridge can remain a dependency throughout. The self-compilation test requires B to build C without invoking the Rust bootstrap compiler.
