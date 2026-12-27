# Declares `flake.lib` so that more than one module can contribute a helper.
#
# flake-parts allows only one definition of an undeclared flake output attribute.
# So a second module that defines `flake.lib.<name>` is reported as a conflicting
# definition of `flake.lib` and is not merged into it. Declared as a lazy attrset,
# `flake.lib` takes attributes from each module. The uses of
# `self.lib.mkStructuralCheck` and `self.lib.mkEffectRunContext` already assume
# this.
{ lib, flake-parts-lib, ... }:
{
  options.flake = flake-parts-lib.mkSubmoduleOptions {
    lib = lib.mkOption {
      type = lib.types.lazyAttrsOf lib.types.raw;
      default = { };
      description = "repository-local nix helpers, exposed as `self.lib`";
    };
  };
}
