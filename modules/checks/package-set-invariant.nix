# Structural invariant: every relevant package has a corresponding check.
#
# Of the smoke tests of the flake's structure only this one is kept. The others
# were tautologies, guaranteed by import-tree and the flake-parts module type
# system, which do not guarantee that packages and checks go together.
#
# The check compares two lists of attribute names that are known at outer eval
# time. So a JSON diff in runCommand (flake.lib.mkStructuralCheck) is enough. A
# harness that evaluates expressions inside the build would not add anything over
# `diff -u`. It would also have to do without the network there, while this check
# has both lists before the build starts.
#
# Exclusions:
#   - default: alias for ironstar
#   - ironstar-release: expensive opt-in, not a check target
#   - frontendAssets: build intermediate, exercised via ironstar
#   - ironstar-docs-deps: build intermediate, exercised via ironstar-docs
#   - playwright-browsers-nixpkgs: shared e2e dependency, exercised
#       via ironstar-docs-e2e, ironstar-e2e
#   - aeneas-toolchain-*: from modules/aeneas-toolchain, which brings their checks
#   - prose-gate-uncomment: exercised via prose-gate
#
# Failure mode: the diff shows package names present in `actual` but
# absent from `expected` (i.e., packages that lack a corresponding check).
{ self, lib, ... }:
{
  perSystem =
    {
      pkgs,
      system,
      ...
    }:
    let
      mkCheck = self.lib.mkStructuralCheck pkgs;
      excluded = [
        "default"
        "ironstar-release"
        "frontendAssets"
        "ironstar-docs-deps"
        "playwright-browsers-nixpkgs"
        "aeneas-toolchain-aeneas"
        "aeneas-toolchain-charon"
        "aeneas-toolchain-lean"
        "prose-gate-uncomment"
      ];
      packages = self.packages.${system};
      checks = self.checks.${system};
      relevantPackageNames = lib.naturalSort (
        builtins.filter (name: !(builtins.elem name excluded)) (builtins.attrNames packages)
      );
      packagesWithChecks = builtins.filter (name: builtins.hasAttr name checks) relevantPackageNames;
    in
    {
      checks.structure-package-set-invariant = mkCheck {
        name = "package-set-invariant";
        actual = relevantPackageNames;
        expected = packagesWithChecks;
      };
    };
}
