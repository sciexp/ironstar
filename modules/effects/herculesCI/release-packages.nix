# herculesCI effect: per-package semantic-release run-context dispatcher.
#
# Per-package fanout: `builtins.readDir ./packages` + `lib.listToAttrs`
# generates one `effects.release-${pkgName}` attribute per directory under
# `packages/`. Each attribute runs in its own bwrap sandbox and dispatches
# either production semantic-release or `apps.preview-version`. Both are flake
# apps, called by the store paths of their programs, which evaluation resolves.
#
# The script chooses between production and preview at RUNTIME. It also chooses
# how to clone, which depends on whether the run is a pull request. Both choices
# are made from the run context that `flake.lib.mkEffectRunContext` resolves.
# modules/lib/effect-run-context.nix says why branch names known at evaluation
# cannot carry those decisions. So every generated script contains both dispatch
# bodies and both clone strategies, and shell `if` statements select between them.
#
# Each package has an effect of its own, as in deploy-sites.nix, because that
# gives per-package evidence in the build service and per-package isolation. A single
# effect that loops over the packages at runtime would not give these. It would
# also need `apps.list-packages-json`, which ironstar leaves out by design.
#
# The effect-name vocabulary is the bare directory name (`release-docs`);
# the `apps.release-packages` and
# `apps.preview-version` argv vocabularies are the `ironstar-`-prefixed
# package name (`ironstar-docs`). The `pkgArg`
# let-binding localises the prefix-mapping at the dispatch boundary.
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

      mkReleaseEffect =
        pkgName:
        withSystem "x86_64-linux" (
          { config, pkgs, ... }:
          let
            hci-effects = inputs.hercules-ci-effects.lib.withPkgs pkgs;

            # Store paths resolved at evaluation, because the bwrap sandbox has
            # no nix daemon for `nix run .#`.
            releasePackagesProgram = config.apps.release-packages.program;
            previewVersionProgram = config.apps.preview-version.program;
            runContextProgram = lib.getExe (self.lib.mkEffectRunContext pkgs);

            # The prefix is added here, for the argument of the apps.
            packageArg = pkgArg pkgName;
            packagePath = "packages/${pkgName}";
          in
          hci-effects.mkEffect {
            name = "release-${pkgName}";

            # mkEffect's defaultInputs do not include git, which the clone below
            # requires. semantic-release also shells out to git for tag/push
            # operations.
            inputs = [ pkgs.git ];

            # A JSON-encoded string, not a nix list. A bare list reaches the
            # derivation as the space-joined `ironstar-ci`, which the build
            # service cannot parse and rejects before the effect starts. The
            # service injects NIXBOT_ID_TOKEN_REQUEST_URL / _TOKEN only when
            # an audience is declared.
            idTokenAudiences = builtins.toJSON [ self.lib.effectIdTokenAudience ];

            # Only destinations named here are written into
            # $HERCULES_CI_SECRETS_JSON. Without this map the current build
            # service does not grant any secrets. A service that ignores the map
            # passes the whole composed secrets file. The left name is what the
            # script reads; the right name is the key in the composed secrets file.
            secretsMap.GITHUB_TOKEN = "GITHUB_TOKEN";

            effectScript = ''
              set -euo pipefail

              echo "=== effects.release-${pkgName} (per-package semantic-release dispatcher) ==="
              echo "package:      ${packageArg}"
              echo "pkg-path:     ${packagePath}"
              echo "branch(eval): ${lib.escapeShellArg (toString branch)}"
              echo "rev:          ${lib.escapeShellArg (toString rev)}"
              echo "shortRev:     ${lib.escapeShellArg (toString shortRev)}"

              eval "$(${runContextProgram} ${lib.escapeShellArg evalBranchArg} ${lib.escapeShellArg (toString shortRev)})"

              echo "run-context:   $IRONSTAR_RUN_CONTEXT_SOURCE"
              echo "event:         $IRONSTAR_EVENT"
              echo "pr-number:     $IRONSTAR_PR_NUMBER"
              echo "is-production: $IRONSTAR_IS_PRODUCTION"

              if [ "$IRONSTAR_IS_PRODUCTION" = true ]; then
                echo "RELEASE-${lib.toUpper pkgName}-ACTION: release"
              else
                echo "RELEASE-${lib.toUpper pkgName}-ACTION: preview-version"
              fi

              export GITHUB_TOKEN="$(jq -r '.GITHUB_TOKEN.data.value' "$HERCULES_CI_SECRETS_JSON")"

              if [ -z "''${GITHUB_TOKEN:-}" ] || [ "$GITHUB_TOKEN" = "null" ]; then
                echo "error: GITHUB_TOKEN missing from \$HERCULES_CI_SECRETS_JSON" >&2
                exit 1
              fi

              # Do not use config.repo.remoteHttpUrl. buildbot-nix puts the App
              # installation token into it, and the echo of the clone URL below
              # would leak it. So the clone URL is hardcoded.
              clone_url="https://github.com/sciexp/ironstar.git"

              clone_dir="$(mktemp -d -t release-${pkgName}-clone.XXXXXX)"

              trap 'rm -rf "$clone_dir"' EXIT

              GIT_REV=${lib.escapeShellArg (toString rev)}
              # Empty when the run has no branch name: a tag push, or a
              # pull-request identity token, which carries no head ref.
              GIT_BRANCH="$IRONSTAR_BRANCH"
              if [ "$IRONSTAR_EVENT" = pull_request ]; then
                # GitHub's refs/pull/<N>/merge is a synthetic test-merge
                # ref recomputed on base advance, head update, or
                # merge-test scheduler fire; the T0 eval SHA drifts from
                # T1 runtime content. refs/pull/<N>/head is the
                # dev-pushed source-branch tip, stable until the next dev
                # push.
                git clone "$clone_url" "$clone_dir"
                git -C "$clone_dir" fetch --tags origin

                # `git fetch origin refs/pull/<N>/head` alone updates
                # FETCH_HEAD but does NOT create the remote-tracking ref. The
                # explicit `+ref:remote-tracking-ref` mapping creates it, as in
                # GitLocalPrMerge of buildbot-nix
                # (buildbot_nix/buildbot_nix/nix_eval.py).
                git -C "$clone_dir" fetch origin \
                  "+refs/pull/$IRONSTAR_PR_NUMBER/head:refs/remotes/origin/pr-$IRONSTAR_PR_NUMBER-head"
                head_sha="$(git -C "$clone_dir" rev-parse "origin/pr-$IRONSTAR_PR_NUMBER-head")"

                echo "RELEASE-CLONE-PR-HEAD: $IRONSTAR_PR_NUMBER $head_sha"
                echo "RELEASE-CLONE-PR-DISPATCH: $IRONSTAR_PR_NUMBER eval-rev=$GIT_REV head=$head_sha"

                echo "RELEASE-CLONE-START: $clone_url $GIT_REV $GIT_BRANCH"

                git -C "$clone_dir" checkout -B "pr-$IRONSTAR_PR_NUMBER-head" "$head_sha"
                echo "RELEASE-CLONE-CHECKOUT: $head_sha"

                # Trivially true post-fetch unless force-push race lost the head ref; set -e propagates abort.
                git -C "$clone_dir" rev-parse --verify "origin/pr-$IRONSTAR_PR_NUMBER-head" >/dev/null
              else
                echo "RELEASE-CLONE-START: $clone_url $GIT_REV $GIT_BRANCH"

                git clone "$clone_url" "$clone_dir"
                git -C "$clone_dir" fetch --tags origin

                if [ -n "$GIT_BRANCH" ]; then
                  checkout_branch="$GIT_BRANCH"
                else
                  checkout_branch="release-${pkgName}-detached"
                fi
                git -C "$clone_dir" checkout -B "$checkout_branch" "$GIT_REV"
                echo "RELEASE-CLONE-CHECKOUT: $GIT_REV"

                # Stale-rev guard: compare clone HEAD against
                # origin/$GIT_BRANCH; abort on mismatch. Skipped for
                # tag/detached pushes where $GIT_BRANCH is empty.
                if [ -n "$GIT_BRANCH" ]; then
                  git -C "$clone_dir" fetch origin "$GIT_BRANCH"
                  head_rev="$(git -C "$clone_dir" rev-parse HEAD)"
                  remote_rev="$(git -C "$clone_dir" rev-parse "origin/$GIT_BRANCH")"
                  if [ "$head_rev" != "$remote_rev" ]; then
                    echo "RELEASE-CLONE-STALE: expected $head_rev remote $remote_rev" >&2
                    exit 1
                  fi
                fi
              fi

              echo "RELEASE-CLONE-READY: $clone_dir"

              # semantic-release's get-git-auth-url.js treats GIT_CREDENTIALS
              # as user:password and constructs the authenticated URL
              # in-process. Releases use only the ironstar-effects-secrets PAT
              # (Read+Write), NOT the buildbot-nix App installation token, which
              # is Read-only.
              #
              # The username MUST NOT be `x-access-token` here. That string is
              # reserved for GitHub App installation tokens (ghs_*) and sends
              # fine-grained PATs (github_pat_*) to the wrong credential
              # validator. git push then fails with "Invalid username or token.
              # Password authentication is not supported for Git operations.",
              # although Bearer auth succeeds for the API. `oauth2` is the
              # conventional username for fine-grained and classic PATs over
              # HTTPS Basic auth.
              export GIT_CREDENTIALS="oauth2:''${GITHUB_TOKEN}"

              # CI=true bypasses semantic-release's env-ci abort.
              # GIT_AUTHOR/COMMITTER are honoured natively without writing
              # .git/config (which the bwrap /nix/store ro-bind would block).
              export CI=true
              export GIT_BRANCH
              export RELEASE_REPO_ROOT="$clone_dir"
              export GIT_AUTHOR_NAME=semantic-release
              export GIT_AUTHOR_EMAIL=semantic-release@ironstar.local
              export GIT_COMMITTER_NAME=semantic-release
              export GIT_COMMITTER_EMAIL=semantic-release@ironstar.local

              # The bwrap sandbox does not bind the working tree, so `.#` cannot
              # resolve. Use the store paths from evaluation.
              RELEASE_PACKAGES=${releasePackagesProgram}
              PREVIEW_VERSION=${previewVersionProgram}

              # Operate from the cloned tree so semantic-release's
              # git-aware operations (tag, push, refs) target the right
              # repository. `apps.release-packages` reads RELEASE_REPO_ROOT
              # but the script also calls `git rev-parse --show-toplevel`
              # transitively via semantic-release; cd into $clone_dir
              # ensures consistency.
              cd "$clone_dir"

              if [ "$IRONSTAR_IS_PRODUCTION" = true ]; then
                # Production path: apps.release-packages dispatches the
                # parametric semantic-release wrapper for ${packageArg}.
                release_log="$(mktemp -t release-${pkgName}-prod.XXXXXX.log)"
                set +e
                "$RELEASE_PACKAGES" ${lib.escapeShellArg packageArg} 2>&1 | tee "$release_log"
                release_rc=''${PIPESTATUS[0]}
                set -e
                if [ "$release_rc" -ne 0 ]; then
                  echo "error: release-${pkgName} production exited $release_rc" >&2
                  exit "$release_rc"
                fi
                echo "RELEASE-${lib.toUpper pkgName}-OK: production"
              else
                # Preview path: apps.preview-version dispatches the
                # parametric semantic-release dry-run wrapper for
                # ${packageArg}. Eval-time-injected node_modules trees
                # avoid any nix-daemon invocation under bwrap.
                preview_log="$(mktemp -t release-${pkgName}-preview.XXXXXX.log)"
                set +e
                "$PREVIEW_VERSION" main ${lib.escapeShellArg packageArg} 2>&1 | tee "$preview_log"
                preview_rc=''${PIPESTATUS[0]}
                set -e
                if [ "$preview_rc" -ne 0 ]; then
                  echo "error: release-${pkgName} preview exited $preview_rc" >&2
                  exit "$preview_rc"
                fi
                echo "RELEASE-${lib.toUpper pkgName}-OK: preview"
              fi

              echo "=== release-${pkgName} effect complete (exit 0) ==="
            '';
          }
        );

      # Per-package effect attrs: { release-docs = ...; }
      releaseEffects = lib.listToAttrs (
        map (pkgName: {
          name = "release-${pkgName}";
          value = mkReleaseEffect pkgName;
        }) packageNames
      );
    in
    {
      onPush.default.outputs.effects = releaseEffects;
    };
}
