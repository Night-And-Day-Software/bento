{
  description = "Bento native compiler";
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs, ... }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" "aarch64-darwin" ];
      eachSystem = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
    in {
      devShells = eachSystem (pkgs: {
        bento = pkgs.mkShellNoCC {
          packages = [ self.packages.${pkgs.stdenv.hostPlatform.system}.default ];
        };
        default = pkgs.mkShell {
          packages = with pkgs; [ cargo rustc rustfmt clippy ];
        };
      });

      packages = eachSystem (pkgs: {
        bento-lsp = pkgs.rustPlatform.buildRustPackage {
          pname = "bento-lsp";
          version = "0.1.0";
          src = pkgs.lib.fileset.toSource {
            root = ../.;
            fileset = pkgs.lib.fileset.unions [
              ../bento/Cargo.toml ../bento/src ../bento/examples/generics.b ../bento/build.rs ../bento/libraries
              ../bento/editor/lsp/Cargo.toml ../bento/editor/lsp/Cargo.lock ../bento/editor/lsp/src ../bento/editor/lsp/tests
            ];
          };
          cargoRoot = "bento/editor/lsp";
          buildAndTestSubdir = "bento/editor/lsp";
          cargoLock.lockFile = ../bento/editor/lsp/Cargo.lock;
          buildType = "debug";
        };

        default = pkgs.rustPlatform.buildRustPackage {
          pname = "bento";
          version = "0.1.0";
          src = pkgs.lib.fileset.toSource {
            root = ../bento;
            fileset = pkgs.lib.fileset.unions [
              ../bento/Cargo.toml ../bento/Cargo.lock ../bento/src ../bento/libraries ../bento/build.rs ../bento/tests ../bento/examples
            ];
          };
          cargoLock.lockFile = ../bento/Cargo.lock;
          buildType = "debug";
          nativeBuildInputs = [ pkgs.makeWrapper ];
          postInstall = ''
            wrapProgram "$out/bin/bento" --set-default CC "${pkgs.stdenv.cc}/bin/cc"
          '';
        };
      });
    };
}
