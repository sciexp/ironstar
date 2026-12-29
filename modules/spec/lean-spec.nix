# The Lean specification builds. Its Rust names, cases and crates are the ones in
# the source, and every fault that spec/check.sh plants is noticed.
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
        lib.trim (builtins.readFile ../../spec/lean-toolchain)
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
        nativeBuildInputs = [
          pkgs.zstd
        ]
        ++ lib.optional pkgs.stdenv.hostPlatform.isLinux pkgs.autoPatchelfHook;
        buildInputs = lib.optional pkgs.stdenv.hostPlatform.isLinux pkgs.stdenv.cc.cc.lib;
        installPhase = "cp -r . $out";
        dontStrip = true;
      };

      tools = {
        nativeBuildInputs = [
          lean
          pkgs.python3
          pkgs.diffutils
        ];
      }
      # Lean's own compiler makes programs that need a loader the sandbox
      # does not have.
      // lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux { LEAN_CC = "cc"; };

      source =
        fileset:
        lib.fileset.toSource {
          root = ../..;
          inherit fileset;
        };

      # Built once: a changed line of Rust leaves it as it is.
      built = pkgs.runCommandCC "lean-spec-built" tools ''
        cp -r ${source ../../spec}/spec $out
        chmod -R u+w $out
        cd $out
        HOME=$TMPDIR lake build -q
      '';

      check =
        name: part: files:
        pkgs.runCommandCC name tools ''
          cp -r ${source files} source
          chmod -R u+w source
          cp -r --preserve=timestamps ${built} source/spec
          chmod -R u+w source/spec
          export HOME=$PWD
          bash source/spec/check.sh ${part} | tee $out
        '';
    in
    {
      options.ironstar.lean = lib.mkOption {
        type = lib.types.listOf lib.types.package;
        default = [ ];
        description = "The Lean that the specification names, where its makers release it for this system.";
      };

      config = lib.optionalAttrs (archives ? ${system}) {
        ironstar.lean = [ lean ];
        # check.sh reads the manifests, the Rust and the cases, and nothing else in
        # `crates`, such as the sources of the web pages.
        checks.lean-spec = check "lean-spec" "source" (
          lib.fileset.fileFilter (
            file:
            lib.any file.hasExt [
              "rs"
              "toml"
              "jsonl"
            ]
          ) ../../crates
        );
        # Apart, because it takes minutes and does not read the Rust.
        checks.lean-spec-faults = check "lean-spec-faults" "faults" (lib.fileset.unions [ ]);
      };
    };
}
