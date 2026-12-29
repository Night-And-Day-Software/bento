# Bento language server

Configure an LSP client for the language ID `bento`, file pattern `*.b` and stdio transport. The server takes no arguments. From the repository root, build a stable local path for the editor command.

```sh
nix build ./nix#bento-lsp --out-link result-lsp
realpath result-lsp/bin/bento-lsp
```

Use the printed absolute path as the command. Rebuild and restart the server after compiler changes. For a development build, use the executable at `lsp/target/debug/bento-lsp` after running the following commands from the repository root.

```sh
nix develop ./nix
cd lsp
cargo build --locked
cargo test --locked
cargo fmt -- --check
cargo clippy --all-targets -- -D warnings
```

## Features and limits

- Opening or editing a document runs Bento's parser, HIR resolution and MIR ownership verification on its in-memory contents. The server publishes the first compiler error and clears it on correction or close. It never links or executes the program.
- Full replacements and incremental edits use UTF-16 positions. Each edit batch is checked as a single file, so the compiler expects a `main` entry point.
- Hover shows declarations and help for contract keywords. Completion suggests keywords, primitive types, local names and members. Go-to-definition and document symbols navigate the current file.
- Navigation uses a token index so it can work while a statement is incomplete. Type inference for member suggestions is approximate. Cross-file lookup and project discovery are outside this server's scope.

Open the [contract example](../bento/examples/contracts.b) and hover over `result`. Change `b != 0` to `b` to see the boolean condition diagnostic.
