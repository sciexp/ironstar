# modules/rust.nix replaces `ln` and `cat` while crate2nix sets up a build of
# one of our crates. The replacements know the calls below and no others.
{ inputs, ... }:
{
  perSystem =
    { pkgs, ... }:
    let
      known = pkgs.writeText "known-calls" ''
        ln -s -f $i/lib/*.rlib $2 #*/
        ln -s -f $i/lib/*.so $i/lib/*.dylib $2 #*/
        cat $i/lib/link >> target/link
        cat $i/lib/link >> target/link.final
        cat $i/lib/link >> target/link.build
      '';
    in
    {
      checks.crate2nix-configure-calls = pkgs.runCommand "crate2nix-configure-calls" { } ''
        grep -E '(^|[^[:alnum:]_./$-])(ln|cat)([[:space:]]|$)' \
          ${inputs.crate2nix}/nix/build-rust-crate/vendored/configure-crate.nix \
          | sed -E 's/^[[:space:]]+//; s/[[:space:]]+$//' > found || true
        if ! diff -u ${known} found; then
          echo "crate2nix calls ln or cat in another way: read the new calls against" >&2
          echo "preConfigure in modules/rust.nix, then list them here" >&2
          exit 1
        fi
        touch $out
      '';
    };
}
