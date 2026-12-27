# Regenerate workspace-level generated nix files.
#
# nix run .#regenerate-bun-nix
# nix run .#regenerate-cargo-nix
{ ... }:
{
  perSystem =
    {
      inputs',
      pkgs,
      lib,
      config,
      ...
    }:
    {
      apps.regenerate-bun-nix = {
        type = "app";
        meta.description = "Regenerate each bun.nix from its bun.lock using the pinned bun2nix and treefmt-format the result.";
        program = lib.getExe (
          pkgs.writeShellApplication {
            name = "regenerate-bun-nix";
            runtimeInputs = [
              inputs'.bun2nix.packages.default
              pkgs.git
              config.treefmt.build.wrapper
            ];
            text = ''
              if [ ! -e Cargo.lock ]; then
                echo "run this in the directory of ironstar's Cargo.lock" >&2
                exit 1
              fi
              for folder in . crates/ironstar/web; do
                echo "Regenerating $folder/bun.nix from bun.lock using pinned bun2nix..."
                bun2nix --lock-file "$folder/bun.lock" --output-file "$folder/bun.nix"
                treefmt "$folder/bun.nix"
                git --no-pager diff --stat -- "$folder/bun.nix" || true
              done
            '';
          }
        );
      };

      apps.regenerate-cargo-nix = {
        type = "app";
        meta.description = "Regenerate Cargo.nix from Cargo.lock/Cargo.toml using the flake-pinned crate2nix and treefmt-format the result.";
        program = lib.getExe (
          pkgs.writeShellApplication {
            name = "regenerate-cargo-nix";
            runtimeInputs = [
              inputs'.crate2nix.packages.default
              config.ironstar.rustToolchain
              pkgs.coreutils
              pkgs.git
              config.treefmt.build.wrapper
            ];
            text = ''
              if [ ! -e Cargo.lock ]; then
                echo "run this in the directory of ironstar's Cargo.lock" >&2
                exit 1
              fi
              echo "Regenerating Cargo.nix from Cargo.lock using the flake-pinned crate2nix..."
              # crate2nix writes down every directory up to the root of the
              # repository, so it runs on a copy that is a root itself.
              copy=$(mktemp -d)
              trap 'rm -rf "$copy"' EXIT
              mkdir "$copy/.git"
              git ls-files -z | xargs -0 tar -c | tar -x -C "$copy"
              (cd "$copy" && crate2nix generate)
              cp "$copy/Cargo.nix" Cargo.nix
              echo "Formatting Cargo.nix with treefmt..."
              treefmt ./Cargo.nix
              sha256sum Cargo.nix Cargo.lock Cargo.toml crates/*/Cargo.toml > cargo-nix.sum
              git --no-pager diff --stat -- ./Cargo.nix || true
            '';
          }
        );
      };
    };
}
