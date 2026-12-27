# deploy-sites.nix - Parametric Cloudflare Workers deploy app.
#
#   nix run .#deploy-sites -- ironstar-docs preview <branch>
#   nix run .#deploy-sites -- ironstar-docs production
#
# The package name is positional argv $1; the script routes it to the
# nix-built CF Worker payload via eval-time injected store paths.
#
# Template bifurcation (writeShellApplication): INTERPOLATION FORM.
# `text` is a nix string that injects the eval-time-computed payload path
# (IRONSTAR_DOCS_PAYLOAD via config.packages.ironstar-docs) into the script
# preamble before the readFile'd sidecar body. The script then dispatches
# on $1 to select which payload to deploy.
#
# runtimeEnv sets IRONSTAR_DOCS_NODE_MODULES to the path of the package's
# node_modules tree. So the writeShellApplication wrapper guarantees that the
# variable is set whenever the script runs, and the .sh body need not export it
# again. The tree comes from pkgs/by-name/ironstar-docs-deps, which provides
# $out/packages/<pkg>/node_modules/.bin/wrangler.
{ ... }:
{
  perSystem =
    {
      config,
      pkgs,
      lib,
      ...
    }:
    {
      apps.deploy-sites = {
        type = "app";
        meta.description = "Deploy an ironstar npm package (ironstar-docs) to Cloudflare Workers in preview or production mode.";
        program = lib.getExe (
          pkgs.writeShellApplication {
            name = "deploy-sites";
            # The script inherits its secrets, CLOUDFLARE_API_TOKEN and
            # CLOUDFLARE_ACCOUNT_ID, from the environment of its caller. It never
            # runs `sops exec-env` itself.
            #
            # sed/awk/grep/find are explicitly declared because the
            # hercules-ci-effects bwrap sandbox PATH does not include them
            # by default. Required for the writeShellApplication invariant
            # that PATH equals runtimeInputs at runtime.
            runtimeInputs = [
              pkgs.nodejs
              pkgs.bun
              pkgs.jq
              pkgs.coreutils
              pkgs.git
              pkgs.gnugrep
              pkgs.gnused
              pkgs.gawk
              pkgs.findutils
            ];
            runtimeEnv = {
              IRONSTAR_DOCS_NODE_MODULES = "${config.packages.ironstar-docs-deps}/packages/docs/node_modules";
            };
            text = ''
              export IRONSTAR_DOCS_PAYLOAD=${lib.escapeShellArg config.packages.ironstar-docs}
              ${builtins.readFile ./deploy-sites.sh}
            '';
          }
        );
      };
    };
}
