# Working on Keldro

Read [the Keldro v0.1 specification](keldro/docs/SPEC.md) before making changes. It describes a proposed language. The Rust bootstrap compiler implements the §27 MVP, records, structured control flow, and §9 ownership checks across the workspace crates under `keldro/src/`. Use `nix develop ./nix` from the repository root for the toolchain. Check the working tree before assuming that a crate, CLI command, or test suite exists.

## Workflow

- Always create or update `keldro/docs/PROGRESS.md` for every task that changes the repository. Record what changed, which checks ran, and what remains open. Include the update in the same feature branch.
- Always work on a feature branch for each change. Commit the changes, push the branch to the remote, then merge it into the repository's default branch after the required checks pass. Never commit directly to the default branch.

## Scope and priorities

- Use §27 as the first end-to-end milestone. Compile the example to a native executable, run it, and verify that it prints `35`.
- Start with the compiler foundation in §25. Add crates and dependencies from §§22–23 as needed for the feature in hand.
- Preserve the §9 example in `keldro/examples/ownership.b`. Test both accepted programs and rejected moves or conflicting borrows. Exercise both paths through joins, loop back edges, partial moves, and reference lifetimes. Keep the native cleanup traces and the independent sequence model passing.
- For language design changes, update the relevant rules and examples together. Flag assumptions about open questions such as the grammar, ABI, lifetimes, contract failure, and package resolution.

## Compiler design

- Bootstrap the `keldro` compiler in Rust. Keldro source files use `.b`.
- Follow §21. Use Logos for lexing and Chumsky for parsing. Preserve source spans for Ariadne diagnostics.
- Resolve names and types in HIR. Keep a dedicated MIR for ownership, contracts, destruction, and optimization. Lower MIR to Cranelift IR, emit native objects, and invoke the platform linker.
- Keep heap allocation explicit and the runtime minimal. Keldro uses ownership and borrowing without a garbage collector.

## Examples and verification

- Follow the syntax in §§3–7. Newlines separate statements. Use semicolons between statements on the same line. Use `const` for immutable bindings and `var` for mutable ones.
- For documentation changes, check links, section references, and examples against the specification. Run `git diff --check` and review new files separately.
- Run `cargo fmt --all -- --check` and `cargo test --workspace` from the workspace root (`keldro/`). Add focused tests for accepted programs and diagnostics for rejected programs.
- Use `keldro test <source.b>` for Keldro's own `declare test` blocks. Run each test file separately. Report which checks ran and any that were unavailable.
