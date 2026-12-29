# Bento for Visual Studio Code

Open a `.b` file to enable syntax highlighting, bracket matching, comment commands and snippets. Try `main`, `fn`, `test`, `bake`, `println` or `format`. The grammar highlights expressions and format specifiers inside strings.

In trusted workspaces, the Bento language server provides compiler diagnostics, completion, hover, go-to-definition and document symbols. It checks the open buffer and reads imported modules from disk. It never executes your program.

## Installation

Install a VSIX with **Extensions → Install from VSIX…**. A package built with a bundled server requires a compatible host. Otherwise put `bento-lsp` on PATH or set `bento.serverPath` to its absolute path in your user settings. An explicit setting takes priority. Use **Bento: Restart Language Server** after rebuilding it. Check **Output → Bento** for startup errors.

## Build from this repository

Use Node.js 22 or newer and npm. From the repository root, build a local language server, then bundle it into the extension. The example targets Linux x64. Select the VSCE target matching your host.

```sh
nix develop ./nix -c cargo build --locked --manifest-path lsp/Cargo.toml
cd editor
npm ci
mkdir -p bin
cp ../lsp/target/debug/bento-lsp bin/
npm test
npm run package -- --target linux-x64
```

For a portable VSIX that uses an external language server, start with a clean checkout without `editor/bin/` and run `npm ci` and `npm run package` in `editor/`.

## Test the extension host

After building, run this from `editor/` with a display available and a bundled server or a server on PATH.

```sh
profile=$(mktemp -d)
code --user-data-dir="$profile/data" --extensions-dir="$profile/extensions" \
  --disable-extensions --extensionDevelopmentPath="$PWD" \
  --extensionTestsPath="$PWD/test/host.js" --wait
```

The test opens a temporary Bento file, verifies diagnostics, completion, hover and navigation, corrects an error and restarts the server.
