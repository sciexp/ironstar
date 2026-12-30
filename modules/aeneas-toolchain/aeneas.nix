# Aeneas from its makers' bundle, with the libraries of its backends below
# share/aeneas/backends.
#
# On macOS it looks for libgmp beside itself. It gets the library's full path
# here, and a new signature, because install_name_tool voids the old one.
{ lib, ... }:
let
  pin = lib.importJSON ./pin.json;
in
{
  perSystem =
    {
      config,
      pkgs,
      system,
      ...
    }:
    let
      inherit (config.aeneas-toolchain) assets;
    in
    {
      packages = lib.optionalAttrs (assets.aeneas ? ${system}) {
        aeneas-toolchain-aeneas =
          pkgs.callPackage
            (
              {
                lib,
                stdenv,
                bintools,
                darwin,
                src,
                version,
              }:
              stdenv.mkDerivation {
                pname = "aeneas";
                inherit src version;
                sourceRoot = ".";

                dontConfigure = true;
                dontBuild = true;
                dontStrip = true;
                dontPatchShebangs = true;

                nativeBuildInputs = lib.optionals stdenv.hostPlatform.isDarwin [
                  bintools
                  darwin.sigtool
                ];

                installPhase = ''
                  runHook preInstall
                  mkdir -p $out/bin $out/share/aeneas
                  cp aeneas $out/bin/aeneas
                  cp -r backends $out/share/aeneas/backends
                ''
                + lib.optionalString stdenv.hostPlatform.isDarwin ''
                  chmod u+w $out/bin/aeneas
                  mkdir -p $out/lib
                  cp libs/* $out/lib/
                  for dep in $(otool -L $out/bin/aeneas | awk 'NR>1 {print $1}'); do
                    case "$dep" in
                      /usr/lib/* | /System/*) ;;
                      @executable_path/libs/*)
                        install_name_tool -change "$dep" "$out/lib/''${dep#@executable_path/libs/}" $out/bin/aeneas
                        ;;
                      *)
                        echo "aeneas: unexpected library reference $dep" >&2
                        exit 1
                        ;;
                    esac
                  done
                  codesign -f -s - $out/bin/aeneas
                ''
                + ''
                  runHook postInstall
                '';

                doInstallCheck = true;
                installCheckPhase = ''
                  runHook preInstallCheck
                  $out/bin/aeneas -version
                  runHook postInstallCheck
                '';

                meta = {
                  description = "Translates Rust, as Charon reads it, to Lean and other provers (prebuilt)";
                  homepage = "https://github.com/AeneasVerif/aeneas";
                  license = lib.licenses.asl20;
                  sourceProvenance = [ lib.sourceTypes.binaryNativeCode ];
                  mainProgram = "aeneas";
                };
              }
            )
            {
              src = assets.aeneas.${system};
              inherit (pin.aeneas) version;
            };
      };
    };
}
