# release-packages.nix - Parametric semantic-release wrapper as a flake app.
#
#   nix run .#release-packages -- ironstar-docs
#   nix run .#release-packages -- ironstar-docs --dry-run
#   nix run .#release-packages -- info ironstar-docs
#
# The package name is positional argv $1. The script configures git, goes to the
# directory of the package, links the node_modules tree whose path was injected
# at evaluation, and invokes semantic-release. With --dry-run it leaves out
# @semantic-release/github. The subcommand `info` prints the latest release.
#
# Hermetic: semantic-release and all plugins are provided by the
# package-specific deps derivation and linked into the package directory
# at runtime. Callers do not need to run `bun install`.
#
# Expected caller environment (CI-only):
#   GITHUB_TOKEN, CI, RELEASE_REPO_ROOT,
#   GIT_AUTHOR_NAME / GIT_AUTHOR_EMAIL,
#   GIT_COMMITTER_NAME / GIT_COMMITTER_EMAIL.
#
# Template bifurcation (writeShellApplication): INTERPOLATION FORM.
# `text` is a nix string that injects the eval-time-computed payload path
# (IRONSTAR_DOCS_PAYLOAD via config.packages.ironstar-docs) into the script
# preamble before the readFile'd sidecar body.
#
# runtimeEnv sets IRONSTAR_DOCS_NODE_MODULES to the path of the package's
# node_modules tree. So the writeShellApplication wrapper guarantees that the
# variable is set whenever the script runs, and the .sh body need not export it
# again. The tree comes from pkgs/by-name/ironstar-docs-deps, which provides
# $out/packages/<pkg>/node_modules/.bin/semantic-release. deploy-sites.nix does
# the same.
{ ... }:
{
  perSystem =
    {
      pkgs,
      lib,
      config,
      ...
    }:
    {
      apps.release-packages = {
        type = "app";
        meta.description = "Run semantic-release for an ironstar npm package (publish, dry-run, or info subcommand).";
        program = lib.getExe (
          pkgs.writeShellApplication {
            name = "release-packages";
            runtimeInputs = [
              pkgs.nodejs
              pkgs.bun
              pkgs.jq
              pkgs.coreutils
              pkgs.git
              pkgs.gnugrep
              # Declare every program that release-packages.sh, a semantic-release
              # plugin or a node_modules helper might run. The bwrap sandbox of
              # the effects does not have the programs of the host on PATH. So a
              # missing input is noticed only at runtime, as `command not found`.
              pkgs.gnused
              pkgs.gawk
              pkgs.findutils
            ];
            runtimeEnv = {
              IRONSTAR_DOCS_NODE_MODULES = "${config.packages.ironstar-docs-deps}/packages/docs/node_modules";
            };
            text = ''
              export IRONSTAR_DOCS_PAYLOAD=${lib.escapeShellArg config.packages.ironstar-docs}
              ${builtins.readFile ./release-packages.sh}
            '';
          }
        );
      };
    };
}
