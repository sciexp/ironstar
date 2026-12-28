# nix run .#regenerate-bun-nix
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
    };
}
