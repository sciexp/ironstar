# herculesCI effect: per-package Cloudflare deployment run-context dispatcher.
#
# Per-package fanout: `builtins.readDir ./packages` + `lib.listToAttrs`
# generates one `effects.deploy-${pkgName}` attribute per directory under
# `packages/`. Each attribute runs in its own bwrap sandbox and dispatches
# `production` or `preview <slug>` to the shared parametric
# `apps.deploy-sites` flake app.
#
# The script chooses production or preview at RUNTIME, from the run context that
# `flake.lib.mkEffectRunContext` resolves. modules/lib/effect-run-context.nix
# says why branch names known at evaluation cannot carry that decision. So every
# generated script contains both dispatch bodies, and a shell `if` selects one.
#
# The effect-name vocabulary is the bare directory name (`docs`);
# the `apps.deploy-sites` argv vocabulary is the
# `ironstar-`-prefixed package name (`ironstar-docs`).
# The `pkgArg` let-binding localises the
# prefix-mapping at the dispatch boundary.
{
  config,
  inputs,
  lib,
  self,
  withSystem,
  ...
}:
{
  herculesCI =
    herculesCI:
    let
      # Null on a tag push, which does not have a branch.
      branch = herculesCI.config.repo.branch;
      shortRev = herculesCI.config.repo.shortRev;
      rev = herculesCI.config.repo.rev;

      # Fallback input for the run-context resolver, known at evaluation. It is
      # used verbatim when the build service does not issue an identity token.
      evalBranchArg = if branch == null then "" else toString branch;

      # Only derivations and the arguments of the apps have the `ironstar-`
      # prefix. An effect is named after the bare directory.
      pkgArg = pkg: "ironstar-${pkg}";

      # One effect for each directory in packages/. readDir returns
      # { docs = "directory"; ... }, and entries of another type are left out.
      packageNames = lib.attrNames (
        lib.filterAttrs (_: type: type == "directory") (builtins.readDir ../../../packages)
      );

      mkDeployEffect =
        pkgName:
        withSystem "x86_64-linux" (
          { config, pkgs, ... }:
          let
            hci-effects = inputs.hercules-ci-effects.lib.withPkgs pkgs;

            # Store paths resolved at evaluation, because the bwrap sandbox has
            # no nix daemon for `nix run .#`.
            deploySitesProgram = config.apps.deploy-sites.program;
            runContextProgram = lib.getExe (self.lib.mkEffectRunContext pkgs);

            # The prefix is added here, for the argument of the app.
            packageArg = pkgArg pkgName;
          in
          hci-effects.mkEffect {
            name = "deploy-${pkgName}";

            # A JSON-encoded string, not a nix list. A bare list reaches the
            # derivation as the space-joined `ironstar-ci`, which the build
            # service cannot parse and rejects before the effect starts. The
            # service injects NIXBOT_ID_TOKEN_REQUEST_URL / _TOKEN only when
            # an audience is declared.
            idTokenAudiences = builtins.toJSON [ self.lib.effectIdTokenAudience ];

            # Only destinations named here are written into
            # $HERCULES_CI_SECRETS_JSON. Without this map the current build
            # service does not grant any secrets. A service that ignores the map
            # passes the whole composed secrets file. Left names are what the
            # script reads; right names are keys in the composed secrets file.
            secretsMap = {
              CLOUDFLARE_API_TOKEN = "CLOUDFLARE_API_TOKEN";
              CLOUDFLARE_ACCOUNT_ID = "CLOUDFLARE_ACCOUNT_ID";
            };

            effectScript = ''
              set -euo pipefail

              echo "=== effects.deploy-${pkgName} (per-package deploy dispatcher) ==="
              echo "package:      ${packageArg}"
              echo "branch(eval): ${lib.escapeShellArg (toString branch)}"
              echo "rev:          ${lib.escapeShellArg (toString rev)}"
              echo "shortRev:     ${lib.escapeShellArg (toString shortRev)}"

              eval "$(${runContextProgram} ${lib.escapeShellArg evalBranchArg} ${lib.escapeShellArg (toString shortRev)})"

              echo "run-context:   $IRONSTAR_RUN_CONTEXT_SOURCE"
              echo "event:         $IRONSTAR_EVENT"
              echo "pr-number:     $IRONSTAR_PR_NUMBER"
              echo "is-production: $IRONSTAR_IS_PRODUCTION"
              echo "preview-slug:  $IRONSTAR_PREVIEW_SLUG"

              if [ "$IRONSTAR_IS_PRODUCTION" = true ]; then
                echo "DEPLOY-${lib.toUpper pkgName}-ACTION: promote"
              else
                echo "DEPLOY-${lib.toUpper pkgName}-ACTION: preview-upload"
              fi

              export CLOUDFLARE_API_TOKEN="$(jq -r '.CLOUDFLARE_API_TOKEN.data.value' "$HERCULES_CI_SECRETS_JSON")"
              export CLOUDFLARE_ACCOUNT_ID="$(jq -r '.CLOUDFLARE_ACCOUNT_ID.data.value' "$HERCULES_CI_SECRETS_JSON")"

              export GIT_REV=${lib.escapeShellArg (toString rev)}
              export GIT_REV_SHORT=${lib.escapeShellArg (toString shortRev)}
              export GIT_REV_SHORT12=${lib.escapeShellArg (builtins.substring 0 12 (toString rev))}
              # Empty when the run has no branch name: a tag push, or a
              # pull-request identity token, which carries no head ref.
              export GIT_BRANCH="$IRONSTAR_BRANCH"
              export GIT_COMMIT_MSG=${lib.escapeShellArg "effect deploy from rev ${toString shortRev}"}
              export GIT_WORKTREE_STATUS=clean

              # whoami and hostname are not on the PATH of the bwrap sandbox, so
              # both values are literals.
              export DEPLOY_DEPLOYER=hercules-ci-effects
              export DEPLOY_HOST=magnetite

              if [ -z "''${CLOUDFLARE_API_TOKEN:-}" ] || [ "$CLOUDFLARE_API_TOKEN" = "null" ]; then
                echo "error: CLOUDFLARE_API_TOKEN missing from \$HERCULES_CI_SECRETS_JSON" >&2
                exit 1
              fi
              if [ -z "''${CLOUDFLARE_ACCOUNT_ID:-}" ] || [ "$CLOUDFLARE_ACCOUNT_ID" = "null" ]; then
                echo "error: CLOUDFLARE_ACCOUNT_ID missing from \$HERCULES_CI_SECRETS_JSON" >&2
                exit 1
              fi

              # The bwrap sandbox does not bind the working tree, so `.#` cannot
              # resolve. Use the store path from evaluation.
              DEPLOY_SITES=${deploySitesProgram}

              if [ "$IRONSTAR_IS_PRODUCTION" = true ]; then
                # Production path: deploy-sites <pkg-arg> production.
                deploy_log="$(mktemp -t deploy-${pkgName}-prod.XXXXXX.log)"
                set +e
                "$DEPLOY_SITES" ${lib.escapeShellArg packageArg} production 2>&1 | tee "$deploy_log"
                deploy_rc=''${PIPESTATUS[0]}
                set -e
                if grep -q "falling back to direct deploy" "$deploy_log"; then
                  echo "DEPLOY-${lib.toUpper pkgName}-ACTION: fresh-deploy-and-promote"
                fi
                if [ "$deploy_rc" -ne 0 ]; then
                  echo "error: deploy-${pkgName} production exited $deploy_rc" >&2
                  exit "$deploy_rc"
                fi
              else
                # Preview path: deploy-sites <pkg-arg> preview <slug>.
                preview_log="$(mktemp -t deploy-${pkgName}-preview.XXXXXX.log)"
                set +e
                "$DEPLOY_SITES" ${lib.escapeShellArg packageArg} preview "$IRONSTAR_PREVIEW_SLUG" 2>&1 | tee "$preview_log"
                upload_rc=''${PIPESTATUS[0]}
                set -e
                preview_url="$(grep -oE 'Preview URL: https://[^[:space:]]+' "$preview_log" | head -1 | awk '{print $3}' || true)"
                if [ -n "$preview_url" ]; then
                  echo "DEPLOY-${lib.toUpper pkgName}-PREVIEW-URL: $preview_url"
                else
                  echo "warning: could not parse preview URL from deploy-sites output" >&2
                fi
                if [ "$upload_rc" -ne 0 ]; then
                  echo "error: deploy-${pkgName} preview exited $upload_rc" >&2
                  exit "$upload_rc"
                fi
              fi

              echo "=== deploy-${pkgName} effect complete (exit 0) ==="
            '';
          }
        );

      # Per-package effect attrs: { deploy-docs = ...; }
      deployEffects = lib.listToAttrs (
        map (pkgName: {
          name = "deploy-${pkgName}";
          value = mkDeployEffect pkgName;
        }) packageNames
      );
    in
    {
      onPush.default.outputs.effects = deployEffects;
    };
}
