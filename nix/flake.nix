{
  description = "Parcel native compiler";
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs, ... }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" "aarch64-darwin" ];
      eachSystem = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
    in {
      devShells = eachSystem (pkgs: {
        parcel = pkgs.mkShellNoCC {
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
        parcel-lsp = pkgs.rustPlatform.buildRustPackage {
          pname = "parcel-lsp";
          version = "0.1.0";
          src = pkgs.lib.fileset.toSource {
            root = ../.;
            fileset = pkgs.lib.fileset.unions [
              ../Cargo.toml ../Cargo.lock ../compiler ../bootstrap ../std ../examples/generics.parcel
              ../editors/vscode/lsp/Cargo.toml ../editors/vscode/lsp/Cargo.lock ../editors/vscode/lsp/src ../editors/vscode/lsp/tests
            ];
          };
          cargoRoot = "editors/vscode/lsp";
          buildAndTestSubdir = "editors/vscode/lsp";
          cargoLock.lockFile = ../editors/vscode/lsp/Cargo.lock;
          buildType = "debug";
        };

        default = parcel;
        parcel = if supportsSelfHosting then pkgs.callPackage ./self-hosted.nix { seed = parcel-bootstrap; } else parcel-bootstrap;

        parcel-bootstrap = pkgs.rustPlatform.buildRustPackage {
          pname = "parcel";
          version = "0.1.0";
          src = pkgs.lib.fileset.toSource {
            root = ../.;
            fileset = pkgs.lib.fileset.unions [
              ../Cargo.toml ../Cargo.lock ../compiler ../bootstrap ../std ../tests ../examples
            ];
          };
          cargoLock.lockFile = ../Cargo.lock;
          buildType = "debug";
          nativeBuildInputs = [ pkgs.makeWrapper ];
          cargoBuildFlags = pkgs.lib.optionals supportsSelfHosting [ "--workspace" "--features" "parcel-clif/portable" ];
          meta.mainProgram = "parcel";
          postInstall = ''
            wrapProgram "$out/bin/parcel" --set-default CC "${pkgs.stdenv.cc}/bin/cc"
            ${pkgs.lib.optionalString supportsSelfHosting ''
              install -Dm755 target/*/debug/libparcel_clif.so "$out/lib/libparcel_clif.so"
            ''}
          '';
        };
      });
    };
}
