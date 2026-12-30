# Lean as its makers release it. Its programs find their libraries, and the
# clang, lld and libc that they link with, beside themselves.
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
        aeneas-toolchain-lean =
          pkgs.callPackage
            (
              {
                lib,
                stdenv,
                zstd,
                autoPatchelfHook,
                zlib,
                src,
                version,
              }:
              stdenv.mkDerivation {
                pname = "lean4-bin";
                inherit src version;

                dontConfigure = true;
                dontBuild = true;
                # Stripping voids the signatures of the programs for macOS.
                dontStrip = true;

                nativeBuildInputs = [ zstd ] ++ lib.optionals stdenv.hostPlatform.isLinux [ autoPatchelfHook ];

                buildInputs = lib.optionals stdenv.hostPlatform.isLinux [
                  stdenv.cc.cc.lib
                  zlib
                ];

                installPhase = ''
                  runHook preInstall
                  mkdir -p $out
                  cp -r . $out
                  runHook postInstall
                '';

                meta = {
                  description = "Lean 4, theorem prover and programming language (official release binaries)";
                  homepage = "https://lean-lang.org";
                  license = lib.licenses.asl20;
                  sourceProvenance = [ lib.sourceTypes.binaryNativeCode ];
                  mainProgram = "lean";
                };
              }
            )
            {
              src = assets.lean.${system};
              inherit (pin.lean) version;
            };
      };
    };
}
