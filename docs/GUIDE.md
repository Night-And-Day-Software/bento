# Installing, using and distributing Parcel

## Install on Linux x86-64

The GitHub package targets Ubuntu 22.04 and newer compatible glibc
systems. You need Bash and a C compiler with development headers. On
Ubuntu or Debian, install the toolchain with `sudo apt install build-essential`.
You can use Parcel without Rust, Cargo or Docker.

For the GitHub CLI installer, sign in with a GitHub account.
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

The package includes the Cranelift bridge, standard library and runtime
sources. Set `PARCEL_CC` to select a different host C compiler. The
Linux installer does not support macOS, Windows or ARM yet.

`parcel build` and package `parcel run` reuse unchanged work by default.
Run `parcel build -v` to see how many functions were reused or whether the
executable is fresh. Use `--no-incremental` to bypass the cache.

## Install on Windows x86-64

Download `parcel-windows-x86_64.tar.gz` and its `.sha256` file from the
[release](https://github.com/Night-And-Day-Software/bento/releases).
In PowerShell, open the download directory and run

```powershell
$archive = "parcel-windows-x86_64.tar.gz"
$expected = ((Get-Content "$archive.sha256" -Raw) -split '\s+')[0]
if ((Get-FileHash $archive -Algorithm SHA256).Hash -ne $expected) { throw "Checksum mismatch" }
tar -xzf $archive
if ($LASTEXITCODE -ne 0) { throw "Extraction failed" }
$env:Path = "$PWD\parcel-windows-x86_64\bin;$env:Path"
parcel --version
parcel new hello
cd hello
parcel run
```

The portable compiler includes the runtime and linker. Ordinary programs
need no MinGW, Visual Studio or Rust installation. The PATH change lasts
for this PowerShell session. To keep using the compiler, add the extracted
`bin` directory to your user PATH.

## Debugging with GDB

Package builds in the dev profile include function names and source lines.
For a standalone file, use `parcel build -g hello.parcel -o hello`, then
run `gdb ./hello`. In GDB, use `break main`, `run`, `next` and `bt` to step
through the source and inspect the call stack. See [native debugging](SPEC.md#native-debugging)
for profile settings and a breakpoint example.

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
[packages and CLI](SPEC.md#24-packages-and-cli) for registries,
version requirements and profiles.

## Building the compiler

The Rust seed uses Logos and Chumsky. The Parcel compiler has its own frontend, ownership checker, MIR, native lowering, linker driver and package manager. Both use Cranelift. See the [language specification](SPEC.md) and [isolated bootstrap procedure](SELF_HOSTING.md#isolated-bootstrap).

### Build and test on x86-64 Linux

Run from the repository root. Keep the shell open for the test commands.

```sh
bash tools/docker.sh
bash tools/bootstrap/lint.sh
bash tools/bootstrap/cli.sh
cat target/bootstrap/BUILD
export PARCEL_CC="$(command -v cc)"
bash tools/bootstrap/cli_check.sh
bash tools/bootstrap/suites.sh target/bootstrap/parcel
```

The [build script](../tools/bootstrap/cli.sh) uses the last local
`target/bootstrap/parcel` or builds the Rust seed on a cold start. It builds
the current Cranelift bridge with Cargo, compiles the new Parcel compiler
once and checks that the new compiler runs the MVP and prints `35` before
replacing the previous build. Both test commands reuse that executable.

Keep the compiler, bridge, `BUILD` and `SHA256SUMS` together. The build
record lists the compiler and seed versions, source revision and seed
digest. Check the recorded files with
`(cd target/bootstrap && sha256sum -c SHA256SUMS)`. A revision ending in
`-dirty` indicates local compiler, library or Rust source changes.

Use `--from-rust` if the previous compiler cannot parse new syntax.
Use `--from-release` to select the [pinned release](../tools/bootstrap/from-release.sh)
instead. The download requires curl and is verified against a pinned SHA-256
digest. For offline use, set `PARCEL_BOOTSTRAP_ARCHIVE` to the archive path.

### Verify self-hosting from Rust

Run the isolated reproducibility audit on x86-64 Linux from the repository
root with a fresh output directory.

```sh
bash tools/docker.sh
bash tools/bootstrap/bootstrap.sh target/abc-01
```

### Package the compiler

To build an installer locally, run `bash tools/distribution/build.sh` and
`bash tools/distribution/test.sh` in the Docker shell. The archive
and checksum appear in `target/dist/`. The local archive targets the container’s glibc.
Use the Ubuntu-built GitHub artifact for distribution.

For a package build, run the distribution build in place of the CLI build
above. It accepts the same seed options. The installed build record is in
`~/.local/lib/parcel/current/lib/BUILD` with the default prefix.

Both CI workflows run Rust formatting and ShellCheck first. Linux packaging
restores the latest available tested compiler from the main branch cache.
A cache miss uses Rust. Only successful main branch tests populate the cache.

Maintainers can publish a persistent release by pushing a version tag
such as `v0.1.0`. GitHub Actions runs the same installation tests before
uploading the archive and checksum to GitHub Releases.
