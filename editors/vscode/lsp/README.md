# Parcel language server

For VS Code, use the [Parcel extension](../README.md).

Configure an LSP client for the language ID `parcel`, file pattern `*.parcel` (excluding the `package.parcel` manifest) and stdio transport. The server takes no arguments. From the repository root, build a stable local path for the editor command.

```sh
cargo build --locked --release --manifest-path editors/vscode/lsp/Cargo.toml
realpath editors/vscode/lsp/target/release/parcel-lsp
```

Use the printed absolute path as the command. Rebuild and restart the server after compiler changes. For a development build, use the executable at `editors/vscode/lsp/target/debug/parcel-lsp` after running the following commands from the repository root.

```sh
bash tools/docker.sh
cd editors/vscode/lsp
cargo build --locked
cargo test --locked
cargo fmt -- --check
cargo clippy --all-targets -- -D warnings
```

## Features and limits

- Opening or editing a document runs Parcel's parser, HIR resolution and MIR ownership verification on its in-memory contents. The server publishes the first compiler error and clears it on correction or close. It never links or executes the program.
- Full replacements and incremental edits use UTF-16 positions. Imports resolve relative to the open document and read dependencies from disk. A library with public declarations can omit `main`.
- Hover shows declarations and help for contract keywords. Completion suggests keywords, primitive types, local names and members. Completion and hover include imported declarations. Go-to-definition can open their source files. Document symbols cover the current file.
- Navigation uses a token index so it can work while a statement is incomplete. Type inference for member suggestions is approximate. Cross-file suggestions require successfully parsed imports. Save dependency edits before checking the importing file. Project discovery remains unsupported.

Open the [contract example](../../../examples/contracts.parcel) and hover over `result`. Change `b != 0` to `b` to see the boolean condition diagnostic.
