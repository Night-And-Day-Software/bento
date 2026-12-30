# Keldro language server

For VS Code, use the [Keldro extension](../README.md).

Configure an LSP client for the language ID `keldro`, file pattern `*.b` and stdio transport. The server takes no arguments. From the repository root, build a stable local path for the editor command.

```sh
nix build ./nix#keldro-lsp --out-link result-lsp
realpath result-lsp/bin/keldro-lsp
```

Use the printed absolute path as the command. Rebuild and restart the server after compiler changes. For a development build, use the executable at `keldro/editor/lsp/target/debug/keldro-lsp` after running the following commands from the repository root.

```sh
nix develop ./nix
cd keldro/editor/lsp
cargo build --locked
cargo test --locked
cargo fmt -- --check
cargo clippy --all-targets -- -D warnings
```

## Features and limits

- Opening or editing a document runs Keldro's parser, HIR resolution and MIR ownership verification on its in-memory contents. The server publishes the first compiler error and clears it on correction or close. It never links or executes the program.
- Full replacements and incremental edits use UTF-16 positions. Imports resolve relative to the open document and read dependencies from disk. A library with public declarations can omit `main`.
- Hover shows declarations and help for contract keywords. Completion suggests keywords, primitive types, local names and members. Completion and hover include imported declarations. Go-to-definition can open their source files. Document symbols cover the current file.
- Navigation uses a token index so it can work while a statement is incomplete. Type inference for member suggestions is approximate. Cross-file suggestions require successfully parsed imports. Save dependency edits before checking the importing file. Project discovery remains unsupported.

Open the [contract example](../../examples/contracts.b) and hover over `result`. Change `b != 0` to `b` to see the boolean condition diagnostic.
