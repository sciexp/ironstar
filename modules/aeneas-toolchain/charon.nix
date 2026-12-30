# Charon, which reads Rust for Aeneas, from the same bundle.
#
# charon-driver is linked against the librustc_driver of one nightly, so the
# toolchain has to be that one. In the bundle for macOS it names the library
# without a directory; it gets the full path here, and a new signature, because
# install_name_tool voids the old one.
#
# On first use charon runs `cargo miri setup`, which builds a standard library
# into $CHARON_CACHE_DIR (~/.cache/charon). That needs a network and a C linker;
# where it fails, charon warns and takes the one of rustc.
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
        aeneas-toolchain-charon =
          pkgs.callPackage
            (
              {
                lib,
                stdenv,
                makeWrapper,
                bintools,
                darwin,
                autoPatchelfHook,
                zlib,
                rustToolchain,
                src,
                version,
              }:
              stdenv.mkDerivation {
                pname = "charon";
                inherit src version;
                sourceRoot = ".";

                dontConfigure = true;
                dontBuild = true;
                dontStrip = true;

                nativeBuildInputs = [
                  makeWrapper
                ]
                ++ lib.optionals stdenv.hostPlatform.isDarwin [
                  bintools
                  darwin.sigtool
                ]
                ++ lib.optionals stdenv.hostPlatform.isLinux [ autoPatchelfHook ];

                buildInputs = lib.optionals stdenv.hostPlatform.isLinux [
                  rustToolchain
                  stdenv.cc.cc.lib
                  zlib
                ];

                runtimeDependencies = lib.optionals stdenv.hostPlatform.isLinux [ rustToolchain ];

                installPhase = ''
                  runHook preInstall
                  mkdir -p $out/bin
                  cp charon charon-driver $out/bin/
                  chmod u+w $out/bin/charon $out/bin/charon-driver
                ''
                + lib.optionalString stdenv.hostPlatform.isDarwin ''
                  for bin in charon charon-driver; do
                    for dep in $(otool -L "$out/bin/$bin" | awk 'NR>1 {print $1}'); do
                      case "$dep" in
                        /usr/lib/* | /System/*) ;;
                        */*)
                          echo "charon: unexpected library reference $dep in $bin" >&2
                          exit 1
                          ;;
                        *)
                          if [ ! -e "${rustToolchain}/lib/$dep" ]; then
                            echo "charon: $bin needs $dep, absent from ${rustToolchain}/lib" >&2
                            exit 1
                          fi
                          install_name_tool -change "$dep" "${rustToolchain}/lib/$dep" "$out/bin/$bin"
                          ;;
                      esac
                    done
                    codesign -f -s - "$out/bin/$bin"
                  done
                ''
                # Without the first variable charon asks for rustup.
                + ''
                  wrapProgram $out/bin/charon \
                    --set CHARON_TOOLCHAIN_IS_IN_PATH 1 \
                    --prefix PATH : "${lib.makeBinPath [ rustToolchain ]}" \
                    ${lib.optionalString stdenv.hostPlatform.isLinux ''--prefix LD_LIBRARY_PATH : "${
                      lib.makeLibraryPath [ rustToolchain ]
                    }"''}
                  runHook postInstall
                '';

                doInstallCheck = true;
                installCheckPhase = ''
                  runHook preInstallCheck
                  $out/bin/charon version
                  $out/bin/charon-driver rustc --version
                  runHook postInstallCheck
                '';

                meta = {
                  description = "Reads Rust for the verification tool Aeneas (prebuilt)";
                  homepage = "https://github.com/AeneasVerif/charon";
                  license = lib.licenses.asl20;
                  sourceProvenance = [ lib.sourceTypes.binaryNativeCode ];
                  mainProgram = "charon";
                };
              }
            )
            {
              src = assets.aeneas.${system};
              inherit (pin.aeneas) version;
              inherit (config.aeneas-toolchain) rustToolchain;
            };
      };
    };
}
