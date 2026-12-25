# The program that fits the first model. ironstar starts it once for each attempt.
{ python3, writeShellScriptBin }:
let
  python = python3.withPackages (ps: [
    # Its tests need a package that nixpkgs does not have for macOS.
    (ps.numpyro.overridePythonAttrs { doCheck = false; })
    ps.pyarrow
  ]);
in
(writeShellScriptBin "ironstar-fit" ''
  exec ${python}/bin/python ${../../../crates/ironstar-predator-prey/worker/fit.py}
'').overrideAttrs
  { passthru = { inherit python; }; }
