{
  crate2nix-regen = {
    root = ../..;
    command = "just nix cargo-nix";
  };
  perSystem =
    { config, ... }:
    {
      crate2nix-regen = {
        inherit (config.ironstar) rustToolchain;
      };
    };
}
