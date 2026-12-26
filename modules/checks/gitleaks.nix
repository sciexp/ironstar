{ lib, ... }:
{
  perSystem =
    { pkgs, ... }:
    {
      checks.gitleaks =
        pkgs.runCommand "gitleaks-check"
          {
            nativeBuildInputs = [ pkgs.gitleaks ];
            # Not self: the check would be another derivation in every repository
            # that holds this directory.
            src = lib.fileset.toSource {
              root = ../../.;
              fileset = ../../.;
            };
          }
          ''
            cd $src
            gitleaks detect --no-git --source . --verbose --redact
            touch $out
          '';
    };
}
