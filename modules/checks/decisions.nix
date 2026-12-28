# docs/decisions.md names the packages from outside that ironstar is made of, and
# docs/reference/dependencies.md credits those that are not standard. This holds
# both against the manifests, and the manifests against the code.
{ lib, ... }:
{
  perSystem =
    { pkgs, ... }:
    let
      root = ../..;
      source = lib.fileset.toSource {
        inherit root;
        fileset = lib.fileset.unions [
          (root + "/Cargo.toml")
          (root + "/docs/decisions.md")
          (root + "/docs/reference/dependencies.md")
          (lib.fileset.fileFilter (file: file.hasExt "rs" || file.name == "Cargo.toml") (root + "/crates"))
        ];
      };
    in
    {
      checks.decisions = pkgs.runCommand "decisions" { nativeBuildInputs = [ pkgs.cargo-machete ]; } ''
        ${pkgs.python3.interpreter} ${./decisions.py} ${source}/docs/decisions.md \
          ${source}/docs/reference/dependencies.md ${source}/Cargo.toml ${source}/crates/*/Cargo.toml

        # It has to find a planted package before it is believed.
        mkdir -p planted/src
        printf '[package]\nname = "planted"\nversion = "0.0.0"\n[dependencies]\nserde = "1"\n' > planted/Cargo.toml
        echo 'fn main() {}' > planted/src/main.rs
        if cargo-machete planted > planted.txt; then
          echo "cargo-machete does not find an unused package" >&2
          exit 1
        fi
        cargo-machete ${source}
        touch $out
      '';
    };
}
