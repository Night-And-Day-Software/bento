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
          PARCEL_LLVM_INCLUDE = "${pkgs.llvmPackages.llvm.dev}/include";
          PARCEL_LLVM_LIB = "${pkgs.llvmPackages.llvm.lib}/lib";
          packages = with pkgs; [ cargo rustc rustfmt clippy python3 shellcheck ]
            ++ pkgs.lib.optionals pkgs.stdenv.hostPlatform.isLinux [ pkgs.bubblewrap ];
        };
      });

      packages = eachSystem (pkgs: {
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

        default = pkgs.rustPlatform.buildRustPackage {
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
          postInstall = ''
            wrapProgram "$out/bin/parcel" --set-default CC "${pkgs.stdenv.cc}/bin/cc"
          '';
        };
      });
    };
}
