{ lib, stdenv, seed, makeWrapper, coreutils, gnugrep, gnused, patchelf }:

stdenv.mkDerivation {
  pname = "keldro";
  version = seed.version;
  src = lib.fileset.toSource {
    root = ../keldro;
    fileset = lib.fileset.unions [
      (lib.fileset.fileFilter (file: file.hasExt "b") ../keldro/bootstrap)
      ../keldro/libraries
      ../keldro/examples/mvp.b
      ../keldro/examples/tests.b
    ];
  };
  nativeBuildInputs = [ makeWrapper patchelf ];
  dontConfigure = true;

  buildPhase = ''
    runHook preBuild
    entry=bootstrap/cli/main.b
    mkdir lib
    cp ${seed}/lib/libkeldro_clif.so lib/
    echo "Building compiler A with the Rust seed"
    ${seed}/bin/keldro build "$entry" -L "$PWD/lib" -l keldro_clif -o compiler-a
    echo "Building compiler B with compiler A"
    KELDRO_CC=${stdenv.cc}/bin/cc LD_LIBRARY_PATH="$PWD/lib" \
      ./compiler-a build "$entry" -L "$PWD/lib" -l keldro_clif -o lib/keldro
    runHook postBuild
  '';

  installPhase = ''
    runHook preInstall
    mkdir -p "$out/bin" "$out/share/keldro"
    cp -R lib "$out/"
    cp -R libraries/* "$out/share/keldro/"
    patchelf --set-rpath "$out/lib" "$out/lib/keldro"
    makeWrapper "$out/lib/keldro" "$out/bin/keldro" \
      --set-default KELDRO_CC ${stdenv.cc}/bin/cc \
      --set-default KELDRO_STDLIB "$out/share/keldro/std" \
      --set-default KELDRO_RUNTIME "$out/share/keldro/host.c" \
      --set-default KELDRO_NET_RUNTIME "$out/share/keldro/net.c" \
      --prefix PATH : ${lib.makeBinPath [ stdenv.cc coreutils gnugrep gnused ]}
    runHook postInstall
  '';

  doInstallCheck = true;
  installCheckPhase = ''
    runHook preInstallCheck
    mkdir consumer
    cp examples/{mvp,tests}.b consumer/
    cd consumer
    env -i "$out/bin/keldro" check mvp.b
    env -i "$out/bin/keldro" run mvp.b > actual
    printf '35\n' | cmp - actual
    env -i "$out/bin/keldro" test tests.b
    runHook postInstallCheck
  '';
  meta.mainProgram = "keldro";
  meta.platforms = [ "x86_64-linux" ];
}
