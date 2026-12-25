# The program that ironstar starts for a fit, on invented years whose parameters are known.
_: {
  perSystem =
    { pkgs, self', ... }:
    {
      checks.ironstar-fit = pkgs.runCommand "ironstar-fit-check" { } ''
        export HOME=$TMPDIR
        ${self'.packages.ironstar-fit.python}/bin/python ${./fit.py} ${self'.packages.ironstar-fit}/bin/ironstar-fit
        touch $out
      '';
    };
}
