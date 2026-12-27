# mkStructuralCheck: runCommand JSON-diff helper for asserting that a
# nix value (typically `attrNames` of some attrset, or a sorted list of
# strings) matches a literal expectation.
#
# Both values are serialized to JSON at outer eval time and embedded as
# `passAsFile` env vars. So the derivation depends on that JSON and not on every
# tracked file in the repo (`inputs.self`). A change elsewhere in the repo
# therefore does not build it again.
#
# Failure mode emits a unified diff, which is readable for set-equality
# failures.
{ ... }:
{
  flake.lib.mkStructuralCheck =
    pkgs:
    {
      name,
      actual,
      expected,
    }:
    pkgs.runCommand "structure-${name}"
      {
        actualJson = builtins.toJSON actual;
        expectedJson = builtins.toJSON expected;
        passAsFile = [
          "actualJson"
          "expectedJson"
        ];
        meta.description = "structural check: ${name}";
      }
      ''
        if ! diff -u "$expectedJsonPath" "$actualJsonPath"; then
          echo ""
          echo "structural check '${name}' failed: actual differs from expected"
          exit 1
        fi
        touch $out
      '';
}
