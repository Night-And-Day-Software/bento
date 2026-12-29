# Bento progress

## Compiler baseline

- Added modules, bundled standard library functions, error propagation, fixed arrays, tuples, and editor support for imports.
- Verified the native MVP prints `35` and ran `git diff --check`.

## §18 native tests

- Implemented named and anonymous `declare test` blocks, implicit assertions in tests, and `bento test <source.b>`. Each suite compiles once and runs one process per test. Production builds exclude test bodies.
- Added CLI and editor diagnostics, a [runnable suite](../examples/tests.b), and [testing rules](SPEC.md#18-testing).
- Passed all 87 compiler workspace tests, 7 LSP tests, formatting and Clippy checks, and both tests in the example. The MVP printed `35`. The independent model matched 522 native traces and rejected 207 invalid sequences. A production executable contained no test-only panic message.
- Discovery covers the entry file. Project-wide discovery remains open alongside package support.
