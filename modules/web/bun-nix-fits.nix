# For `prePatch` of a build that installs packages with bun2nix's hook: stops
# unless bun.nix is what bun2nix writes from bun.lock. The packages come from
# bun.nix, and bun looks for those of bun.lock. If one is missing, the hook's bun
# does not come to an end in a sandbox without network, and says nothing.
{
  flake.lib.bunNixFits =
    {
      lib,
      bun2nix,
      nixfmt,
      bunNix,
    }:
    ''
      ${lib.getExe' bun2nix "bun2nix"} --lock-file bun.lock --output-file "$TMPDIR/bun.nix"
      cp --no-preserve=mode ${bunNix} "$TMPDIR/committed-bun.nix"
      ${lib.getExe nixfmt} "$TMPDIR/bun.nix" "$TMPDIR/committed-bun.nix"
      if ! cmp "$TMPDIR/bun.nix" "$TMPDIR/committed-bun.nix"; then
        echo "bun.nix does not fit bun.lock; write it again with: nix run .#regenerate-bun-nix" >&2
        exit 1
      fi
    '';
}
