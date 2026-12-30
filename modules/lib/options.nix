# Functions that several modules and packages share, as `inputs.self.lib.<name>`.
{ flake-parts-lib, lib, ... }:
{
  options.flake = flake-parts-lib.mkSubmoduleOptions {
    lib = lib.mkOption {
      type = lib.types.lazyAttrsOf lib.types.raw;
      default = { };
      description = "Functions for the modules and packages of this project, each set by one module.";
    };
  };
}
