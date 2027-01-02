# Working on Parcel

Read [the Parcel v0.1 specification](docs/SPEC.md) before making changes. It describes a proposed language. The compiler in `compiler/` is written in Parcel and is self-hosting: it rebuilds itself byte for byte on x86-64 Linux (see [self-hosting](docs/SELF_HOSTING.md)). The Rust seed compiler in `bootstrap/` builds it. Keep the two in step. The standard library is in `std/` and its C runtime is in `std/runtime/`. The repository root is the Cargo workspace root. Use `bash tools/docker.sh` from there for the toolchain. Check the working tree before assuming that a crate, CLI command, or test suite exists.

## Workflow

- Always create or update [`docs/PROGRESS.md`](docs/PROGRESS.md) for every task that changes the repository. Record what changed, which checks ran, and what remains open. Include the update in the same feature branch.
- Always work on a feature branch for each change. Commit the changes, push the branch to the remote, then merge it into the repository's default branch after the required checks pass. Never commit directly to the default branch.

## Scope and priorities

- Use §27 as the first end-to-end milestone. Compile the example to a native executable, run it, and verify that it prints `35`.
- Start with the compiler foundation in §25. Add crates and dependencies from §§22–23 as needed for the feature in hand.
- Preserve the §9 example in `examples/ownership.parcel`. Test both accepted programs and rejected moves or conflicting borrows. Exercise both paths through joins, loop back edges, partial moves, and reference lifetimes. Keep the native cleanup traces and the independent sequence model passing.
- For language design changes, update the relevant rules and examples together. Flag assumptions about open questions such as the grammar, ABI, lifetimes, contract failure, and package resolution.

## Compiler design

- `compiler/` is the self-hosted `parcel` compiler and `bootstrap/` is the Rust seed. Make language and compiler changes in both. Parcel source files use `.parcel`.
- Follow §21. In the Rust seed, use Logos for lexing and Chumsky for parsing. Preserve source spans for Ariadne diagnostics.
- Resolve names and types in HIR. Keep a dedicated MIR for ownership, contracts, destruction, and optimization. Lower MIR to Cranelift IR, emit native objects, and invoke the platform linker.
- Keep heap allocation explicit and the runtime minimal. Parcel uses ownership and borrowing without a garbage collector.

## Examples and verification

- Follow the syntax in §§3–7. Newlines separate statements. Use semicolons between statements on the same line. Use `const` for immutable bindings and `var` for mutable ones.
- For documentation changes, check links, section references, and examples against the specification. Run `git diff --check` and review new files separately.
- Run `bash tools/bootstrap/lint.sh` first, then `cargo test --workspace` from the repository root. Add focused tests for accepted programs and diagnostics for rejected programs.
- Use `parcel test <source.parcel>` for Parcel's own `declare test` blocks. Run each test file separately. Report which checks ran and any that were unavailable.
- On x86-64 Linux, build current Parcel sources once with a compatible self-hosted compiler. Check `target/bootstrap/parcel` first. If needed, use a known-good compiler from another worktree read-only. Run the build from the current worktree so `cli.sh` stages a separate compiler and current Cranelift bridge here. Test the newly built binary and keep its `BUILD` and `SHA256SUMS` alongside it. Use the Rust seed (`bash tools/bootstrap/cli.sh --from-rust`) only if no compatible compiler is available or Rust bootstrap testing was explicitly requested.

  If using another worktree, set `PARCEL_SEED` to an absolute compiler path before starting `bash tools/docker.sh`. The launcher mounts its directory read-only. Otherwise the example uses the local compiler.

  ```bash
  (
    set -e
    export PARCEL_SEED="${PARCEL_SEED:-$PWD/target/bootstrap/parcel}"
    seed_dir="$(dirname "$PARCEL_SEED")"
    (cd "$seed_dir" && sha256sum -c SHA256SUMS)
    export PARCEL_SEED_REVISION="$(sed -n 's/^revision=//p' "$seed_dir/BUILD")"
    bash tools/bootstrap/cli.sh
    bash tools/bootstrap/cli_check.sh target/bootstrap/parcel
    PARCEL_CC="$(command -v cc)" bash tools/bootstrap/suites.sh target/bootstrap/parcel
  )
  ```

- For explicit source and reproducibility audits, run `bash tools/bootstrap/verify.sh` after building the Rust seed and `bash tools/bootstrap/bootstrap.sh <fresh dir>`.
