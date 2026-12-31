{
  description = "Keldro native compiler";
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs, ... }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" "aarch64-darwin" ];
      eachSystem = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
    in {
      devShells = eachSystem (pkgs: {
        keldro = pkgs.mkShellNoCC {
          packages = [ self.packages.${pkgs.stdenv.hostPlatform.system}.default ];
        };
        default = pkgs.mkShell {
          packages = with pkgs; [ cargo rustc rustfmt clippy python3 ]
            ++ pkgs.lib.optionals pkgs.stdenv.hostPlatform.isLinux [ pkgs.bubblewrap ];
        };
      });

      packages = eachSystem (pkgs: let
        supportsSelfHosting = pkgs.stdenv.hostPlatform.system == "x86_64-linux";
      in rec {
        keldro-lsp = pkgs.rustPlatform.buildRustPackage {
          pname = "keldro-lsp";
          version = "0.1.0";
          src = pkgs.lib.fileset.toSource {
            root = ../.;
            fileset = pkgs.lib.fileset.unions [
              ../keldro/Cargo.toml ../keldro/bootstrap ../keldro/src ../keldro/examples/generics.b ../keldro/libraries
              ../keldro/editor/lsp/Cargo.toml ../keldro/editor/lsp/Cargo.lock ../keldro/editor/lsp/src ../keldro/editor/lsp/tests
            ];
          };
          cargoRoot = "keldro/editor/lsp";
          buildAndTestSubdir = "keldro/editor/lsp";
          cargoLock.lockFile = ../keldro/editor/lsp/Cargo.lock;
          buildType = "debug";
        };

        default = keldro;
        keldro = if supportsSelfHosting then pkgs.callPackage ./self-hosted.nix { seed = keldro-bootstrap; } else keldro-bootstrap;

        keldro-bootstrap = pkgs.rustPlatform.buildRustPackage {
          pname = "keldro";
          version = "0.1.0";
          src = pkgs.lib.fileset.toSource {
            root = ../keldro;
            fileset = pkgs.lib.fileset.unions [
              ../keldro/Cargo.toml ../keldro/bootstrap ../keldro/Cargo.lock ../keldro/src ../keldro/libraries ../keldro/tests ../keldro/examples
            ];
          };
          cargoLock.lockFile = ../keldro/Cargo.lock;
          buildType = "debug";
          nativeBuildInputs = [ pkgs.makeWrapper ];
          cargoBuildFlags = pkgs.lib.optionals supportsSelfHosting [ "--workspace" "--features" "keldro-clif/portable" ];
          meta.mainProgram = "keldro";
          postInstall = ''
            wrapProgram "$out/bin/keldro" --set-default CC "${pkgs.stdenv.cc}/bin/cc"
            ${pkgs.lib.optionalString supportsSelfHosting ''
              install -Dm755 target/*/debug/libkeldro_clif.so "$out/lib/libkeldro_clif.so"
            ''}
          '';
        };
      });
    };
}
