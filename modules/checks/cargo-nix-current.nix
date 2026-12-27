# Cargo.nix was made from the manifests and the lock as they are now. The
# program that makes it writes down the sums of those files and of Cargo.nix, and
# they are compared here. Without the sums a changed feature would go unnoticed,
# because it leaves every version as it is. So would a Cargo.nix that git put
# together from two branches. A new member is not in the list of sums, but it
# changes Cargo.lock, which is.
#
# crate2nix has a check that makes the file again. With a dependency from git it
# needs a build during evaluation, and it does not allow the file to be formatted.
{ lib, ... }:
let
  # Cargo finds these by their place, so a new one does not change a manifest.
  targets = lib.concatMap (
    file:
    let
      place = lib.removePrefix "${toString ../../crates}/" (toString file);
      found = builtins.match "[^/]+/((tests|examples|benches)/([^/]+|[^/]+/main)[.]rs)" place;
    in
    lib.optional (found != null) (builtins.head found)
  ) (lib.fileset.toList ../../crates);
in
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
            sed -n 's/^ *"\(\(tests\|examples\|benches\)\/.*\.rs\)"$/\1/p' Cargo.nix | sort > $TMPDIR/listed
            if ! diff $TMPDIR/listed <(printf '%s\n' ${lib.escapeShellArgs targets} | sort); then
              echo "Cargo.nix lists other tests or examples than there are; run \`just nix cargo-nix\`" >&2
              exit 1
            fi
            touch $out
          '';
    };
}
