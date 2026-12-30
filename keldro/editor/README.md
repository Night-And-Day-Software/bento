# Keldro for Visual Studio Code

Open a `.b` file in a trusted workspace. The extension starts its bundled TypeScript server automatically. No compiler installation is required for IntelliSense.

## Run from source

1. Install Node.js 22 or newer, npm and VS Code. From the repository root run the following commands.

   ```sh
   cd keldro/editor
   npm ci
   npm run compile
   code .
   ```

2. In VS Code press **F5** with **Run Keldro Extension** selected. The prelaunch task compiles both bundles. Open `counter.b` in the Extension Development Host. Trust the sample workspace if prompted and appropriate.
3. Press **Ctrl+Space** for completions, **F12** for definitions and **Ctrl+Shift+O** (macOS **Cmd+Shift+O**) for the Outline list. Try typing `Counter.new(` or `@bake(std.`. In `compile.b`, hover over `prevent` or request signature help inside `compile.assert(`.
4. Use `npm run watch` in a separate terminal to rebundle on save. Run **Keldro: Restart Language Server** for server edits or reload the host for client edits. Check **Output → Keldro** for startup errors.

Run `npm test` for type checking, TextMate and LSP tests. Run `npm run package` to create a portable VSIX, then choose **Extensions → Install from VSIX…**.

## Layout and Yeoman

The checked-in workspace is ready to use. To bootstrap a separate extension, install Yeoman and the VS Code generator. The npm package is `generator-code` and its Yeoman command is `yo code`.

```sh
npm install --global yo@8.1.0 generator-code@1.12.0
yo code
```

Choose **New Extension (TypeScript)**, enter a new name and select npm. Alternatively, from this directory run `npm run scaffold -- ../my-extension -t=ts -q` for a separate starter without global installation. Both commands generate the standard starter. To reproduce this layout, move its activation code into the client, create the server workspace and register both in the root manifest.

```text
editor/
  package.json                 VS Code contributions and npm workspaces
  tsconfig.json                shared TypeScript checks
  build.js                     esbuild bundles into dist/
  client/package.json          vscode-languageclient
  client/src/extension.ts      activation, IPC and restart
  server/package.json          vscode-languageserver
  server/src/server.ts         protocol handlers
  server/src/document.ts       source index and diagnostics
  server/src/catalog.ts        built-ins and snippets
  language-configuration.json  comments, pairing and folding
  syntaxes/keldro.tmLanguage.json
  snippets/keldro.json
  .vscode/                     F5 and prelaunch task
  test/                        grammar, protocol and host checks
```

For Keldro projects the compiler already provides templates. From the repository root enter `nix develop ./nix#keldro` once, then use `keldro new hello` or `keldro new tools --lib`. Run `keldro run` inside the application. The same compiler binary handles each invocation.

## Coverage

The server indexes open buffers, including identifiers in interpolation. It recognizes declarations, parameters and simple receivers. Direct local imports such as `@bake(tools.arithmetic as calc)` and `@bake("utils.b")` resolve public declarations from an open buffer or a file up to 2 MB. Folder, selective and package imports, lexical shadowing and generic inference have limited or no support. The `declare pub fn` snippet inserts `declare pub name(...)` following Keldro syntax. Select text and type `<` to surround it for generics. Angle brackets do not auto-close during comparisons.

Live checks cover delimiters, unfinished comments and literals, and missing declaration names. For full compiler diagnostics including ownership and hybrid proofs, set `keldro.serverPath` to the absolute path of the [Rust language server](lsp/README.md). It replaces the bundled server and has its own feature set. Clear the setting to restore TypeScript signature help.

## Extension host test

With a display available, run from this directory after compiling.

```sh
profile=$(mktemp -d)
code --user-data-dir="$profile/data" --extensions-dir="$profile/extensions" \
  --disable-extensions --extensionDevelopmentPath="$PWD" \
  --extensionTestsPath="$PWD/test/host.js" --wait
```
