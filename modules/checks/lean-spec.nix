# The Lean specification builds, its Rust names and crates are the ones in the
# source, and every fault that spec/lean/check.sh plants is noticed.
{ ... }:
{
  perSystem =
    {
      pkgs,
      lib,
      system,
      ...
    }:
    let
      version = lib.removePrefix "leanprover/lean4:v" (
        lib.trim (builtins.readFile ../../spec/lean/lean-toolchain)
      );
      # Proofs can break between versions of Lean, so it is exactly the one the
      # specification names, as its makers release it, and not nixpkgs' own.
      archives = {
        aarch64-darwin = {
          name = "darwin_aarch64";
          hash = "sha256-SaytqHSa0TQ+/xIko9JRCsYe1TNj03tec46MWH596r0=";
        };
        x86_64-linux = {
          name = "linux";
          hash = "sha256-K3qx7YuS0uar+vQTRII7UQBk28nAJgysc+tJarLepus=";
        };
      };
      archive = archives.${system};
      lean = pkgs.stdenv.mkDerivation {
        pname = "lean";
        inherit version;
        src = pkgs.fetchurl {
          url = "https://github.com/leanprover/lean4/releases/download/v${version}/lean-${version}-${archive.name}.tar.zst";
          inherit (archive) hash;
        };
        nativeBuildInputs = [ pkgs.zstd ] ++ lib.optional pkgs.stdenv.isLinux pkgs.autoPatchelfHook;
        buildInputs = lib.optional pkgs.stdenv.isLinux pkgs.stdenv.cc.cc.lib;
        installPhase = "cp -r . $out";
        dontStrip = true;
      };
    in
    lib.optionalAttrs (archives ? ${system}) {
      checks.lean-spec =
        pkgs.runCommandCC "lean-spec"
          (
            {
              nativeBuildInputs = [
                lean
                pkgs.python3
                pkgs.diffutils
              ];
              src = lib.fileset.toSource {
                root = ../..;
                fileset = lib.fileset.unions [
                  ../../spec/lean
                  ../../crates
                ];
              };
            }
            # Lean's own compiler makes programs that need a loader the sandbox
            # does not have.
            // lib.optionalAttrs pkgs.stdenv.isLinux { LEAN_CC = "cc"; }
          )
          ''
            cp -r $src source
            chmod -R u+w source
            export HOME=$PWD
            bash source/spec/lean/check.sh | tee $out
          '';
    };
}
