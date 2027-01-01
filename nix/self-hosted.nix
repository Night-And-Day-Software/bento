{ lib, stdenv, seed, makeWrapper, coreutils, gnugrep, gnused, patchelf }:

stdenv.mkDerivation {
  pname = "parcel";
  version = seed.version;
  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      (lib.fileset.fileFilter (file: file.hasExt "parcel") ../compiler)
      ../std
      ../examples/mvp.parcel
      ../examples/tests.parcel
    ];
  };
  nativeBuildInputs = [ makeWrapper patchelf ];
  dontConfigure = true;

  buildPhase = ''
    runHook preBuild
    entry=compiler/cli/main.parcel
    mkdir lib
    cp ${seed}/lib/libparcel_clif.so lib/
    echo "Building compiler A with the Rust seed"
    ${seed}/bin/parcel build "$entry" -L "$PWD/lib" -l parcel_clif -o compiler-a
    echo "Building compiler B with compiler A"
    PARCEL_CC=${stdenv.cc}/bin/cc LD_LIBRARY_PATH="$PWD/lib" \
      ./compiler-a build "$entry" -L "$PWD/lib" -l parcel_clif -o lib/parcel
    runHook postBuild
  '';

  installPhase = ''
    runHook preInstall
    mkdir -p "$out/bin" "$out/share/parcel"
    cp -R lib "$out/"
    cp -R std/* "$out/share/parcel/"
    patchelf --set-rpath "$out/lib" "$out/lib/parcel"
    makeWrapper "$out/lib/parcel" "$out/bin/parcel" \
      --set-default PARCEL_CC ${stdenv.cc}/bin/cc \
      --set-default PARCEL_STDLIB "$out/share/parcel" \
      --set-default PARCEL_RUNTIME "$out/share/parcel/runtime/host.c" \
      --set-default PARCEL_NET_RUNTIME "$out/share/parcel/runtime/net.c" \
      --prefix PATH : ${lib.makeBinPath [ stdenv.cc coreutils gnugrep gnused ]}
    runHook postInstall
  '';

  doInstallCheck = true;
  installCheckPhase = ''
    runHook preInstallCheck
    mkdir consumer
    cp examples/{mvp,tests}.parcel consumer/
    cd consumer
    env -i "$out/bin/parcel" check mvp.parcel
    env -i "$out/bin/parcel" run mvp.parcel > actual
    printf '35\n' | cmp - actual
    env -i "$out/bin/parcel" test tests.parcel
    runHook postInstallCheck
  '';
  meta.mainProgram = "parcel";
  meta.platforms = [ "x86_64-linux" ];
}
