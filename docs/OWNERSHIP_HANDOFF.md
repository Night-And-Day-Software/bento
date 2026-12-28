# Bento ownership handoff

Implement the remaining ownership limitations in the existing Rust compiler. Start with [AGENTS.md](../AGENTS.md), [SPEC.md](SPEC.md) §§5, 9–11, 16, 21 and 27, and the [ownership audit](OWNERSHIP_AUDIT.md). Check the working tree before editing. The compiler and tests may still be uncommitted.

## Starting point

The compiler already checks moves, definite initialization, partial moves of owned records, control-flow joins, loop back edges, last uses of local references, and input-derived reference returns. It generates native cleanup for normal exits. Preserve the [control-flow example](../examples/ownership_flow.b) and the existing rejection tests.

**Start with a record that borrows one string and owns another.** Follow it through construction, a call, a return, and destruction. Pair it with a function that tries to return a record borrowing a local string. The valid program must run after the callee exits. The invalid program must fail because the referent dies too early. This pair exercises the representation and lifetime changes below.

## Implementation order

### 1. Track ownership and origins per field

- [HIR](../crates/bento-cli/src/hir.rs) currently flattens records into leaf slots. The layout builder rejects borrowed fields, and `Scope::bind` applies one mode to every leaf. Preserve each field's declared mode, lifetime, and path through layout, packing, parameters, results, and nested records. Distinguish a record containing references from a reference to a record.
- Replace the single function-wide set of possible return sources with per-result information where the signature permits it. Protect every possible origin when a branch can select either input. Never infer an origin from one observed execution.
- Carry this information through [MIR](../crates/bento-cli/src/mir.rs), the [verifier](../crates/bento-cli/src/mir/verify.rs), and [native code generation](../crates/bento-cli/src/codegen.rs). Revisit `Call`, `Field`, `ReturnRecord`, discarded results, and the caller-owned result buffer. A borrowed field must never free its referent. Copying or cloning a record must never duplicate exclusive access.
- Test independent field lifetimes, nested records, moves of owned siblings, escaping locals, conflicting field borrows, and exact cleanup of mixed records. Include a case where using one returned field should leave an unrelated input available.

### 2. Generalize lifetime checking

The current resolver infers a return lifetime from a single reference input or matches named lifetimes. Extend it to represent outlives constraints and validate them at definitions and calls. Preserve the origin chain through reborrows and forwarded results.

Test permitted shortening, a reversed bound, transitive bounds, unrelated lifetimes, and ambiguous elision. Include an exclusive reborrow that prevents use of its parent until the child's last use. Check whether a write through a mutable reference could leave a shorter-lived reference in longer-lived storage.

### 3. Support reference rebinding

Preserve existing write-through behavior such as `value += 1` on `ref mut int`. Distinguish permission to change a binding from permission to mutate its referent. Define how a mutable reference binding acquires a new target.

The verifier's `reference_uses` assumes one `Pin` per local, and `merge` requires identical loans. Track reaching definitions, kill the old loan only when safe, and merge possible targets across branches and loops. The backend currently updates a Rust-side slot mapping for `Pin`. A runtime choice of target needs an address stored in generated code or passed through block parameters.

Test switching targets, continued use of a derived borrow, immutable rebinding, branch-dependent targets, zero iterations, and loop-carried references. Run both branch outcomes and verify which object actually changes.

### 4. Implement class destruction

Build on §11's `declare drop(self:ref mut Self)` and the existing scope cleanup. Define when an instance becomes initialized, when its destructor runs relative to field cleanup, and how partial moves interact with a destructor that can inspect the whole instance. A safe initial policy is to reject partial moves from instances with a custom destructor unless full initialization at destruction is guaranteed.

Extend the [native trace tests](../crates/bento-cli/src/codegen.rs) and [trace wrapper](../crates/bento-cli/tests/fixtures/trace.c). Check identity, order, and exactly-once cleanup on overwrite, move, ignored return, nested exit, early return, break, and continue. Never invoke a destructor on an uninitialized or moved-out instance. Section 16 permits abort without unwinding. Track abnormal-exit cleanup separately.

## Design decisions to record

The proposal leaves precise lifetime rules open. Document any new syntax for record lifetimes, outlives bounds, or rebinding, plus variance, copy eligibility, and destructor ordering. Update the specification and examples together. Keep uncertain cases conservative and explain rejected programs with source spans.

## Verification and handback

Run from the repository root. Ensure new compiler files and fixtures are visible to the Git-backed Nix flake.

```sh
nix develop -c cargo fmt --all -- --check
nix develop -c cargo test --workspace
nix develop -c cargo clippy --workspace --all-targets -- -D warnings
nix build
./result/bin/bento run examples/mvp.b
./result/bin/bento run examples/ownership_flow.b
nix shell nixpkgs#python3 nixpkgs#valgrind -c python3 tests/ownership_sequences.py result/bin/bento --valgrind
git diff --check
```

The previous x86-64 Linux baseline was 30 Rust tests, MVP output `35`, and 729 [model sequences](../tests/ownership_sequences.py) with 522 accepted and 207 rejected. The model covers two string owners. Add dedicated coverage for each new feature.

Use [the ownership test helpers](../crates/bento-cli/tests/ownership.rs) to run positive cases natively and check specific negative diagnostics under both `check` and `build`. Parser failures cannot establish ownership enforcement. Add malformed MIR tests, run the new executables under Valgrind, and update the audit with results, unsupported cases, and platforms actually tested. Keep general safety claims bounded by that evidence.
