# Parcel

Parcel is an experimental systems programming language with ownership and
borrowing. Its compiler is self-hosting: the compiler written in Parcel
rebuilds itself byte for byte on x86-64 Linux. Source files use `.parcel`.

## NixOS and Home Manager

On x86-64 Linux, `parcel` and `default` install the self-hosted compiler.
The package includes the Cranelift bridge and standard library, and supplies
the C toolchain and runtime paths automatically. You can try it without
installing anything into your profile.

```sh
nix run 'github:Night-And-Day-Software/bento?dir=nix' -- --version
```

Add this input to your dotfiles flake.

```nix
inputs.parcel.url = "github:Night-And-Day-Software/bento?dir=nix";
```

For Home Manager, pass `extraSpecialArgs = { inherit inputs; };` to your
Home Manager configuration and add the packages in a module.

```nix
{ inputs, pkgs, ... }:
let
  tools = inputs.parcel.packages.${pkgs.stdenv.hostPlatform.system};
in {
  home.packages = [ tools.parcel tools.parcel-lsp ];
}
```

For a system-wide installation, pass `specialArgs = { inherit inputs; };`
to `nixosSystem` and use `environment.systemPackages` in the module instead.
The LSP is optional. Run `nix flake update parcel` to update the pin, then
rebuild your configuration.

The first build compiles the Rust seed, uses it to build compiler A and
installs the compiler B built by A. The seed is available separately as
`parcel-bootstrap`. Choose one compiler per profile because both provide
`bin/parcel`. On aarch64 Linux and Darwin the default remains the Rust seed.

## Install on Linux x86-64

The GitHub package targets Ubuntu 22.04 and newer compatible glibc
systems. You need Bash and a C compiler with development headers. On
Ubuntu or Debian, install the toolchain with `sudo apt install build-essential`.
You can use Parcel without Rust, Cargo or Nix.

Sign in with GitHub to download an Actions artifact.
If you have the GitHub CLI, run `gh auth login` first, then run

```bash
gh api -H 'Accept: application/vnd.github.raw+json' \
  repos/Night-And-Day-Software/bento/contents/install.sh > install-parcel.sh &&
  bash install-parcel.sh
```

Alternatively, open [Package Parcel](https://github.com/Night-And-Day-Software/bento/actions/workflows/package.yml),
choose a successful main run and download the **parcel-linux-x86_64**
artifact. Unzip it and run these commands in the extracted directory.
Tagged [releases](https://github.com/Night-And-Day-Software/bento/releases)
provide the same archive and checksum directly.

```bash
sha256sum -c parcel-linux-x86_64.tar.gz.sha256 &&
  tar -xzf parcel-linux-x86_64.tar.gz &&
  bash parcel-linux-x86_64/install.sh
```

The installer puts `parcel` in `~/.local/bin`. If needed, add
`export PATH="$HOME/.local/bin:$PATH"` to your shell profile and reopen
the terminal. Run the installer again to upgrade. Override the installation
prefix with `PARCEL_PREFIX`. To remove the default installation, run
`bash ~/.local/lib/parcel/current/install.sh --uninstall`.

The [Parcel web bundler](https://parceljs.org) also installs a `parcel`
command. If you have both, check which one your `PATH` finds first.

## Run your first program

```bash
parcel --version
cat > hello.parcel <<'PARCEL'
@bake(std.io)
declare main() {
    io.println("Hello, Parcel!")
}
PARCEL
parcel fmt hello.parcel
parcel check hello.parcel
parcel run hello.parcel
parcel build hello.parcel -o hello
./hello
```

The package includes the Cranelift bridge, standard library and runtime
sources. Set `PARCEL_CC` to select a different host C compiler. The
Linux installer does not support macOS, Windows or ARM yet.

`parcel build` and package `parcel run` reuse unchanged work by default.
Run `parcel build -v` to see how many functions were reused or whether the
executable is fresh. Use `--no-incremental` to bypass the cache.

## Packages

```bash
parcel new mathkit --lib
parcel new hello --entry app/start.parcel
cd hello
parcel add mathkit --path ../mathkit
parcel fmt
parcel fmt --check
parcel run
```

Use `parcel fmt` to format the entry and sources under `src/` and `tests/`.
Use `parcel fmt --check` in CI to report files that need formatting without
writing to them. Both commands accept a single source path.

Each package has a `package.parcel` manifest. The entry point can be any
`.parcel` file inside the package.

```text
package "hello" {
    version = "0.1.0"
    entry = "app/start.parcel"
    dependencies {
        mathkit = { path = "../mathkit" }
    }
}
```

Import a dependency with `@bake(pkg.mathkit)`. See
[packages and CLI](docs/SPEC.md#24-packages-and-cli) for registries,
version requirements and profiles.

## Repository layout

| Path | Contents |
| --- | --- |
| [compiler/](compiler/) | The self-hosted compiler, written in Parcel |
| [bootstrap/](bootstrap/) | The Rust seed compiler that builds the first generation |
| [std/](std/) | Standard library and C runtime |
| [examples/](examples/) | Example programs and language test suites |
| [tests/](tests/) | Rust test harness for both compilers |
| [docs/](docs/) | Specification, self-hosting notes and progress log |
| [editors/](editors/) | VS Code extension and language servers |
| [tools/](tools/) | Bootstrap and distribution scripts |
| [skills/](skills/) | Coding-agent skill for writing Parcel |

## Building the compiler

The Rust seed uses Logos and Chumsky. The Parcel compiler has its own frontend, ownership checker, MIR, native lowering, linker driver and package manager. Both use Cranelift. See the [language specification](docs/SPEC.md) and [isolated bootstrap procedure](docs/SELF_HOSTING.md#isolated-bootstrap).

### Build with a released compiler

On x86-64 Linux with glibc 2.35 or newer, run this from the repository root
with Bash, curl, GNU coreutils, tar, gzip, patchelf, Cargo, Rust and a C toolchain.

```sh
bash tools/bootstrap/from-release.sh
target/bootstrap/parcel check examples/mvp.parcel
```

The [bootstrap script](tools/bootstrap/from-release.sh) verifies the downloaded
archive against a pinned SHA-256 digest before extraction. It compiles the
checkout with the released Parcel compiler, builds the current Cranelift
bridge with Cargo and links it into the new compiler. It then
checks that the new compiler runs the MVP and prints `35`. Keep the resulting
compiler and bridge together in `target/bootstrap/`. Run it from the checkout
so it finds the standard library and C runtime. For offline builds set
`PARCEL_BOOTSTRAP_ARCHIVE` to the local archive path.

### Verify self-hosting from Rust

Use the Rust seed when introducing syntax the
pinned compiler cannot parse. On x86-64 Linux, run the following from the
repository root with a fresh output directory.

```sh
nix develop ./nix
bash tools/bootstrap/bootstrap.sh target/abc-01
```

To build an installer locally, run `bash tools/distribution/build.sh` and
`bash tools/distribution/test.sh` in the Nix shell. The archive
and checksum appear in `target/dist/`. Local Nix builds reference the
Nix store. Use the Ubuntu-built GitHub artifact for distribution.

For the same build used by routine Linux packaging CI, run
`bash tools/distribution/build.sh --from-release` followed by
`bash tools/distribution/test.sh`. On relevant pull requests and pushes to
`main`, CI uses the pinned compiler and builds only the bridge with Rust.
Version tags and manual runs build from the Rust seed.

Maintainers can publish a persistent release by pushing a version tag
such as `v0.1.0`. GitHub Actions runs the same installation tests before
uploading the archive and checksum to GitHub Releases.
