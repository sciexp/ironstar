# Cargo.nix was made from the manifests and the lock as they are now. The
# program that makes it writes down the sums of them and of Cargo.nix, which are
# compared here: a changed feature changes no version and would otherwise go
# unnoticed, and so would a Cargo.nix that git put together from two branches. A
# member that is new, and so not in the list, changes Cargo.lock, which is.
#
# crate2nix has a check that makes the file again. With a dependency from git it
# needs a build during evaluation, and it does not allow the file to be formatted.
{ lib, ... }:
{
  perSystem =
    { pkgs, ... }:
    {
      checks.cargo-nix-current =
        pkgs.runCommand "cargo-nix-current"
          {
            src = lib.fileset.toSource {
              root = ../..;
              fileset = lib.fileset.unions [
                ../../Cargo.lock
                ../../Cargo.nix
                ../../Cargo.toml
                ../../cargo-nix.sum
                (lib.fileset.fileFilter (file: file.name == "Cargo.toml") ../../crates)
              ];
            };
          }
          ''
            cd $src
            if ! sha256sum --check --quiet cargo-nix.sum; then
              echo "Cargo.nix is not what these files give; run \`just nix cargo-nix\`" >&2
              exit 1
            fi
            touch $out
          '';
    };
}
