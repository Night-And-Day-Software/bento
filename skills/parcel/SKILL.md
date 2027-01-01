---
name: parcel
description: Write, debug, and test programs in the Parcel systems programming language (.parcel files and package.parcel manifests). Use for Parcel syntax, ownership diagnostics, standard library calls, and native builds. Excludes the JavaScript Parcel bundler.
license: Apache-2.0
---

# Write Parcel programs

Check nearby `.parcel` files for conventions. In the language repository,
[the specification](../../docs/SPEC.md) describes a proposed language.
Confirm support with the target compiler and a matching [example](../../examples/).
For library calls, check the exported signatures in [std](../../std/) and
§19 for compiler built-ins. If using this skill outside the checkout,
use the project's sources and installed toolchain to verify behavior.

## Start with a runnable example

Save this as `counter.parcel` to exercise mutation and a named test in one file.

```parcel
@bake(std.io)

declare increment(value: ref mut int) {
    value += 1
}

declare main() {
    var count = 34
    increment(ref mut count)
    io.println(count)
}

declare test "increment updates the caller" {
    var count = 0
    increment(ref mut count)
    assert_eq(count, 1)
}
```

- Put `@bake` imports before declarations. Use the final path component as
  the namespace. Functions are private by default. Export with
  `pub declare double(x: int) -> int { return x * 2 }`.
- Use `const` for immutable bindings and `var` for mutation. Separate
  statements with newlines or use semicolons on the same line. Start
  line comments with `--`.
- Integer literals default to `int` (i64), decimals to `number` (f64).
  Convert explicitly with `as`. Check narrowing and overflow cases.
- For recoverable failures, propagate `Option<T>` or `Result<T, E>` with
  postfix `?` in a compatible function. At the boundary, handle every
  variant with `match` and `case`. See [errors.parcel](../../examples/errors.parcel).

## Diagnose moves and borrows

Trace the reported value from its last initialization to the failing use.
Check the signature at each call and follow individual fields through
branches and loop iterations. A moved field can prevent using the whole record.

- Passing an owned string by value transfers it. For read-only access,
  accept `text: ref string` and call with `ref message`. Use `.clone()`
  when both sides need independent owners.
- For mutation, use a mutable source and `ref mut` on both sides of the
  call. Finish all shared reads before taking exclusive access. Check
  later uses of derived references that keep a borrow live.
- At a join, ensure every path initializes the value before its next use.
  In a loop, check the next iteration after each `continue`. See
  [ownership.parcel](../../examples/ownership.parcel) and §9.

## Verify the change

Confirm `parcel --version` identifies the language compiler. In this
repository, prefer `target/bootstrap/parcel` and inspect `target/bootstrap/BUILD`
for the exact revision. Follow the [build instructions](../../README.md#build-and-test-on-x86-64-linux)
if a rebuild is needed. Identify which compiler you tested.
If the self-hosted linker cannot find `/usr/bin/cc`, set
`export PARCEL_CC="$(command -v cc)"` in a shell with a working C compiler.

```sh
parcel fmt --check counter.parcel
parcel check counter.parcel
parcel test counter.parcel
parcel run counter.parcel
```

Expect one passing test and output `35` from the program. Use
`parcel build counter.parcel -o counter` to keep a native executable.
Run each explicit test file separately. For a rejected program, verify
the diagnostic points to the intended error.

For package work, locate the nearest `package.parcel` and read its entry
and dependencies. Import a direct dependency with `@bake(pkg.mathkit)`
for a package named `mathkit`. Omit the source argument to check or run
the package. Package-wide `parcel test` covers the entry and sources under
`src/` and `tests/`. See [packages and CLI](../../docs/SPEC.md#24-packages-and-cli).
