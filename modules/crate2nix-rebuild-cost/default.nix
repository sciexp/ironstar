# Shows what a change costs in a Rust workspace that crate2nix builds: the app
# `crate2nix-rebuild-cost`, and a check of what it works out.
{
  perSystem =
    { pkgs, ... }:
    let
      python = pkgs.python3.interpreter;
    in
    {
      apps.crate2nix-rebuild-cost = {
        type = "app";
        meta.description = "Build our own crates again and time it, or show what a change makes Nix build";
        # nix and git are the caller's own.
        program = "${pkgs.writeShellScript "crate2nix-rebuild-cost" ''
          exec ${python} ${./rebuild_cost.py} "$@"
        ''}";
      };
      checks.crate2nix-rebuild-cost = pkgs.runCommand "crate2nix-rebuild-cost" { } ''
        cp ${./rebuild_cost.py} rebuild_cost.py
        cp ${./rebuild_cost_test.py} rebuild_cost_test.py
        ${python} -m unittest rebuild_cost_test
        touch $out
      '';
    };
}
