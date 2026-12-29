# Bento progress

## Compiler baseline

- Added modules, bundled standard library functions, error propagation, fixed arrays, tuples, and editor support for imports.
- Verified the native MVP prints `35` and ran `git diff --check`.

## §18 native tests

- Implemented named and anonymous `declare test` blocks, implicit assertions in tests, and `bento test <source.b>`. Each suite compiles once and runs one process per test. Production builds exclude test bodies.
- Added CLI and editor diagnostics, a [runnable suite](../examples/tests.b), and [testing rules](SPEC.md#18-testing).
- Passed all 87 compiler workspace tests, 7 LSP tests, formatting and Clippy checks, and both tests in the example. The MVP printed `35`. The independent model matched 522 native traces and rejected 207 invalid sequences. A production executable contained no test-only panic message.
- Discovery covers the entry file. Project-wide discovery remains open alongside package support.

## §19 Box and List

- Added [heap owners](SPEC.md#bootstrap-boxes-and-lists) to the prelude, checked their method signatures in MIR and emitted native operations for allocation, growth, indexing, borrowing, cloning and destruction. Existing user-defined Box and List records can shadow the built-ins.
- Added a [runnable example](../examples/heap.b), [Bento tests](../examples/heap_tests.b) and compiler tests for invalid moves, conflicting loans, rejected element types, bounds failures, module imports and malformed MIR.
- Passed workspace formatting, runtime formatting, Clippy with warnings denied, 92 compiler tests and 7 LSP tests. Ran the two Bento suites separately with 5 and 2 passes. The native MVP printed `35`. Checked documentation links and anchors, ran the new spec example and passed `git diff --check` including staged files.
- On x86-64 Linux, Valgrind found no errors or leaks running the five heap test bodies together as a native program. The independent ownership model matched 522 native traces under Valgrind and rejected 207 invalid sequences.
- Stored references and custom destructors in heap elements remain unsupported. Use an element reference for compound updates and further projections. The native layout remains private. Other targets were not tested.
