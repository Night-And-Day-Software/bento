# Keldro

Keldro is an experimental systems programming language with ownership,
borrowing and a self-hosted native compiler.

## NixOS and Home Manager

On x86-64 Linux, the default package is compiler B, built by the
Keldro-written compiler A. The package includes the Cranelift bridge,
standard library, runtime and a reference to the Nix C toolchain. You
do not need shell exports or the separate installer.

Add this input to your dotfiles flake. The private repository requires
GitHub SSH access when updating the lock file.

```nix
inputs.keldro.url = "git+ssh://git@github.com/Night-And-Day-Software/bento.git?ref=main&dir=nix";
```

Inside a Home Manager module with `inputs` in scope, use

```nix
{ inputs, pkgs, ... }:
let
  packages = inputs.keldro.packages.${pkgs.stdenv.hostPlatform.system};
in {
  home.packages = [ packages.keldro packages.keldro-lsp ];
}
```

Pass `extraSpecialArgs = { inherit inputs; };` to standalone Home Manager
if needed. For a NixOS module, use `specialArgs = { inherit inputs; };`
on `nixosSystem` and put the packages in `environment.systemPackages`.
Update with `nix flake update keldro` and rebuild your configuration.

The Rust compiler is available as `keldro-bootstrap`. Both compilers
provide the command `keldro`, so install only one in a profile. On
aarch64 Linux and Darwin the default remains the Rust compiler.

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
