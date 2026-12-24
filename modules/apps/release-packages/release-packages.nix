# release-packages.nix - Parametric semantic-release wrapper as a flake app.
#
#   nix run .#release-packages -- ironstar-docs
#   nix run .#release-packages -- ironstar-docs --dry-run
#   nix run .#release-packages -- info ironstar-docs
#
# The package name is positional argv $1. The script routes to its package
# directory using eval-time injected node_modules paths, configures git,
# invokes semantic-release, filters @semantic-release/github when
# --dry-run is set, and provides an `info` subcommand.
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
# Per-package node_modules trees are injected via runtimeEnv (vanixiets
# modules/apps/release/release.nix:61-63 pattern) so the writeShellApplication
# wrapper guarantees they are present at script invocation time without
# requiring re-export inside the .sh body. The deps derivations land at
# pkgs/by-name/ironstar-docs-deps and produce
# $out/packages/<pkg>/node_modules/.bin/semantic-release. Mirrors the
# obh.35 IRONSTAR_*_NODE_MODULES wiring pattern in deploy-sites.nix.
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
              # Explicitly declare every host-PATH binary that
              # release-packages.sh OR any transitive semantic-release
              # plugin / node_modules helper might shell out to. The
              # buildbot-effects bwrap sandbox provides only /nix/store
              # ro-bind + writeShellApplication runtimeInputs PATH (no
              # host PATH binaries); a missing input surfaces only at
              # runtime as `command not found`.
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
