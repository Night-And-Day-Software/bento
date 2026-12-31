# Keldro

Keldro is an experimental systems programming language with ownership,
borrowing and a self-hosted native compiler.

## Install on Linux x86-64

The GitHub package targets Ubuntu 22.04 and newer compatible glibc
systems. You need Bash and a C compiler with development headers. On
Ubuntu or Debian, install the toolchain with `sudo apt install build-essential`.
You can use Keldro without Rust, Cargo or Nix.

This repository is private. Sign in with a GitHub account that has access.
If you have the GitHub CLI, run `gh auth login` first, then run

```bash
gh api -H 'Accept: application/vnd.github.raw+json' \
  repos/Night-And-Day-Software/bento/contents/install.sh > install-keldro.sh &&
  bash install-keldro.sh
```

Alternatively, open [Package Keldro](https://github.com/Night-And-Day-Software/bento/actions/workflows/package.yml),
choose a successful main run and download the **keldro-linux-x86_64**
artifact. Unzip it and run these commands in the extracted directory.
Tagged [releases](https://github.com/Night-And-Day-Software/bento/releases)
provide the same archive and checksum directly.

```bash
sha256sum -c keldro-linux-x86_64.tar.gz.sha256 &&
  tar -xzf keldro-linux-x86_64.tar.gz &&
  bash keldro-linux-x86_64/install.sh
```

The installer puts `keldro` in `~/.local/bin`. If needed, add
`export PATH="$HOME/.local/bin:$PATH"` to your shell profile and reopen
the terminal. Run the installer again to upgrade. Override the installation
prefix with `KELDRO_PREFIX`. To remove the default installation, run
`bash ~/.local/lib/keldro/current/install.sh --uninstall`.

## Run your first program

```bash
keldro --version
cat > hello.b <<'KELDRO'
@bake(std.io)
declare main() {
    io.println("Hello, Keldro!")
}
KELDRO
keldro check hello.b
keldro run hello.b
keldro build hello.b -o hello
./hello
```

The package includes the Cranelift bridge, standard library and runtime
sources. Set `KELDRO_CC` to select a different host C compiler. The
Linux installer does not support macOS, Windows or ARM yet.

## Building the compiler

The Rust seed uses Logos and Chumsky. The Keldro compiler has its own frontend, ownership checker, MIR, native lowering and linker driver. Both use Cranelift. See the [language specification](keldro/docs/SPEC.md) and [isolated bootstrap procedure](keldro/docs/SELF_HOSTING.md#isolated-bootstrap).

On x86-64 Linux, run the following from the repository root with a fresh output directory.

```sh
nix develop ./nix
cd keldro
bash bootstrap/tools/bootstrap.sh target/abc-01
```


To build an installer locally, run `bash distribution/build.sh` and
`bash distribution/test.sh` from `keldro/` in the Nix shell. The archive
and checksum appear in `target/dist/`. Local Nix builds reference the
Nix store. Use the Ubuntu-built GitHub artifact for distribution.

Maintainers can publish a persistent release by pushing a version tag
such as `v0.1.0`. GitHub Actions runs the same installation tests before
uploading the archive and checksum to GitHub Releases.
