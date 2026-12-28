# Bento ownership handoff

The four ownership milestones are implemented for the bootstrap subset. See the [ownership audit](OWNERSHIP_AUDIT.md) for verification results and the [specification](SPEC.md) §§9–11 for the current rules.

## Implementation map

- [HIR](../crates/bento-hir/src/lib.rs) preserves field modes, instantiates record lifetime arguments and computes possible input sources for each result. See [the nested record example](../examples/ownership_records.b).
- [MIR](../crates/bento-mir/src/lib.rs) lowers calls, discarded results, binding updates and scope exits. Its [verifier](../crates/bento-mir/src/verify.rs) tracks live references, derived loans and possible origins through control flow. See [the rebinding example](../examples/ownership_rebind.b).
- [Native code generation](../crates/bento-codegen/src/lib.rs) stores runtime reference targets and class initialization flags. The [class fixture](../crates/bento-codegen/tests/fixtures/classes.b) and [trace wrapper](../crates/bento-codegen/tests/fixtures/trace.c) check nested cleanup and allocation identity.

## Remaining design questions

General subtyping, reference replacement through borrowed storage, custom destructors on classes containing loans, recursive layouts and unwinding require additional design. Keep the conservative diagnostics until the verifier and native representations can support these cases. The other class features in §11, including user-defined constructors and general methods, remain separate language work.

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

Use [the ownership test helpers](../crates/bento-cli/tests/ownership.rs) to run positive cases natively and check specific negative diagnostics under both `check` and `build`. Parser failures cannot establish ownership enforcement. Add malformed MIR tests, run the new executables under Valgrind, and update the audit with results, unsupported cases, and platforms actually tested. Keep general safety claims bounded by that evidence.
