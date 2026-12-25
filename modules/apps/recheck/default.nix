# Shows what a change costs in a Rust workspace that crate2nix builds: the app
# `recheck`, and a check of what it works out.
#
# The original is kit/recheck in the repository this comes from. A project that
# has to build alone holds a copy in its modules/apps/recheck; the copy itself
# is not edited.
{
  perSystem =
    { pkgs, ... }:
    let
      python = pkgs.python3.interpreter;
    in
    {
      apps.recheck = {
        type = "app";
        meta.description = "Build our own crates again and time it, or show what a change makes Nix build";
        # nix and git are the caller's own.
        program = "${pkgs.writeShellScript "recheck" ''
          exec ${python} ${./recheck.py} "$@"
        ''}";
      };
      checks.recheck = pkgs.runCommand "recheck" { } ''
        cp ${./recheck.py} recheck.py
        cp ${./recheck_test.py} recheck_test.py
        ${python} -m unittest recheck_test
        touch $out
      '';
    };
}
