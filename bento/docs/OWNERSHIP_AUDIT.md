# Ownership audit

The [v0.1 specification](SPEC.md) describes more than the current compiler implements. This audit covers §§4–6, 9–11, 14, 21 and 27 on x86-64 Linux. **Bento does not have a general memory-safety guarantee.** The checked subset now includes structured control flow, integers, floats, characters, booleans, owned strings, nested records and references with inferred or named lifetimes.

## Findings and fixes

- **Explicit transfers were silently copied for integers.** Before the fix, `var x = 12; const y = move x; io.println(x)` printed 12. A function taking `x:ref int` could also `return move x`. Both now fail ownership checking. We interpret §9's explicit transfer rule as overriding automatic copying when the programmer writes `move`. Plain reads of integers, including through references, still copy. This was a semantic violation. Neither case demonstrated a heap error.
- **Commented ownership operations could execute.** The lexer treated a multiline opening delimiter as a line comment. A closing delimiter following another line comment allowed an intervening reassignment to execute and release the original string. The lexer now skips through the closing delimiter and diagnoses unterminated comments. See `commented_transfers_have_no_effect`.
- **Lowering erased ownership information.** Reads and moves previously emitted the same load. Slot types and reference modes were insufficient to independently validate the resulting instructions. MIR now distinguishes reads, transfers, slot releases, and temporary drops. A [verifier](../src/bento-mir/src/verify.rs) checks emitted instructions independently of the source traversal. The backend accepts a verified program and runs Cranelift's IR verifier before defining each function. This closes a verification gap. No native double free or use-after-free was reproduced in the supported subset.

## Coverage against the specification

All nine original positive/negative probe pairs now run as [semantic integration tests](../src/bento-cli/tests/ownership.rs). Each positive program compiles, links and runs. Each negative program must produce its expected diagnostic during both `check` and `build`. See also the [CLI tests](../src/bento-cli/tests/cli.rs) and [sequence model](../tests/ownership_sequences.py).

| Feature | Status | Evidence and boundary |
|---|---|---|
| Ownership transfers, copying and reinitialization | Implemented for supported values | Numbers, characters and booleans copy. Strings move. Explicit moves consume even copyable values. The independent model covers two string bindings |
| Definite initialization | Implemented | Typed locals can be initialized later. A read requires initialization on every reachable incoming edge. A second possible assignment to a constant fails |
| Control-flow joins and loops | Implemented for structured statements | Branches, zero iterations, back edges, inclusive and exclusive ranges, nested blocks, break, continue and early returns are checked. Conditions are not constant-folded during analysis |
| Partial moves | Implemented for records | Nested fields have distinct places. Disjoint fields can be borrowed or moved independently. A whole-record use requires all fields. Literals evaluate in source order before layout. Owned records can cross calls and returns |
| Aliasing and loan duration | Implemented for local references and parameters | A backward analysis finds last uses, including loop-carried uses. Reborrows retain their ancestor places. Assignment through an exclusive reference updates its target |
| Returned references and dangling locals | Implemented for input-derived returns | A single reference input allows lifetime elision. Named lifetimes identify possible input sources. All possible sources remain protected when callers retain the result. Returning a local or unrelated input fails |
| Record field lifetimes | Implemented for flattened records | Nested borrowed fields have per-result source sets. Named outlives bounds permit transitive shortening. A whole-record borrow can retain all matching leaves. General subtyping is outside this subset |
| Rebinding | Implemented for mutable bindings | A new address replaces the old definition. Child borrows retain the original origins. Branches and loops merge possible targets. Reference replacement through borrowed storage is rejected |
| Deterministic destruction | Implemented for normal exits of supported owners | Native traces cover scope exit, reassignment, temporaries, break, continue and return. Custom destructors run before field cleanup and require wholly owned fields. Partial moves are rejected for these classes. Unwinding remains unsupported |
| Other targets and abnormal exits | Unverified | No native validation on other architectures or claim of cleanup after a trap, allocation failure or process abort |

## Lowering and native evidence

HIR resolves each leaf field to an independent slot. MIR evaluates right-hand sides before overwriting destinations. Each control-flow edge transports slot state. The forward worklist intersects definite initialization and unions possible ownership and prior writes until the loop states stabilize. Temporary registers must be consumed before crossing a basic block edge. A short-circuit expression preserves its enclosing registers and merges possible moves at its join. A separate backward analysis follows reference uses across successors. The verifier checks loan conflicts, return origins and owner transfers before native code generation.

The enum cleanup trace checks that cloning, replacing and matching an enum allocate and release only active string payloads.

The backend uses the null state of each owned string slot as a drop flag. Taking a string clears the old slot. Cleanup skips empty slots, including along branches where a sibling path still owns the string. Aggregate returns use caller-provided stack storage. References carry slot addresses. Cranelift checks the generated IR, while Bento enforces ownership.

Four MIR mutation tests cover 16 malformed variants. The [native trace helper](../runtime/trace.rs) assigns allocation identities and optionally checks each printed string against live allocations. The [codegen tests](../src/bento-codegen/src/lib.rs) exercise [control flow](../src/bento-codegen/tests/fixtures/cleanup.b), [string replacement](../src/bento-codegen/tests/fixtures/destruction.b), [mixed records](../examples/ownership_records.b) and [class destruction](../src/bento-codegen/tests/fixtures/classes.b).

An outer class and its first nested field can share an initialization flag. Clearing it after the outer destructor skipped the nested destructor during development. The backend now clears the flag on transfer or at the end of the leaf's lifetime. The trace asserts both calls and the subsequent release. [Rebinding](../examples/ownership_rebind.b) stores runtime addresses in stack slots so branch and loop choices survive joins.

## Reproduction and results

From the Cargo workspace (`bento/`) with Nix flakes enabled, run

```sh
nix build ../nix
nix develop ../nix -c cargo fmt --all -- --check
nix develop ../nix -c cargo clippy --workspace --all-targets -- -D warnings
nix develop ../nix -c cargo test --workspace -- --nocapture --test-threads=1
nix shell nixpkgs#python3 nixpkgs#valgrind -c python3 tests/ownership_sequences.py result/bin/bento --valgrind
```

- The workspace contains 77 tests, including seven module tests, 41 ownership integration tests, 20 general CLI tests, four MIR mutation tests and five native cleanup traces. All passed with no ignored cases.
- The independent model enumerates all 729 length-three sequences from nine operations on two strings. It checks accepted programs against predicted native output and requires the expected moved-binding diagnostic for rejected programs.
- On x86-64 Linux, 522 accepted traces matched and 207 invalid traces failed at the first invalid access. Valgrind recorded 1,868 allocations and 1,868 frees for the combined model. Eight separate runs of the ownership examples and native fixtures recorded another 58 allocations and 58 frees. All nine runs reported zero errors and zero bytes live at exit.
- The [control-flow example](../examples/ownership_flow.b) and [record fixture](../src/bento-cli/tests/fixtures/records.b) exercise paths outside the bounded model.

The model covers a finite set of programs. Neither it nor dynamic memory checks prove safety for every program.
