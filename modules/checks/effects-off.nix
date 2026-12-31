# At this repository's own address a build server only builds and checks. An
# effect would run there with the server's rights, so the flake gives none:
# not for a push to main, a pushed tag, an event such as a green pull request,
# or a schedule. The planted effects, one of each kind, show that each would be
# seen.
{ config, lib, ... }:
let
  # What the build server calls the flake's `herculesCI` with.
  given =
    herculesCI:
    { branch, tag }:
    let
      repo = {
        inherit branch tag;
        ref = if tag == null then "refs/heads/${branch}" else "refs/tags/${tag}";
        owner = "sciexp";
        name = "ironstar";
        rev = "0000000000000000000000000000000000000000";
        shortRev = "0000000";
        remoteHttpUrl = null;
        forgeType = "github";
      };
    in
    herculesCI (
      repo
      // {
        primaryRepo = repo;
        herculesCI = {
          apiBaseUrl = null;
          ciSystems = null;
        };
      }
    );

  jobs =
    kind: jobs:
    lib.concatLists (
      lib.mapAttrsToList (
        job: value: map (name: "${kind}.${job}.${name}") (lib.attrNames (value.outputs.effects or { }))
      ) jobs
    );
  effectsOf =
    herculesCI:
    lib.unique (
      lib.concatMap
        (
          push:
          let
            out = given herculesCI push;
          in
          jobs "onPush" (out.onPush or { })
          ++ jobs "onSchedule" (out.onSchedule or { })
          ++ lib.concatLists (
            lib.mapAttrsToList (
              event: effects: map (name: "onEvent.${event}.${name}") (lib.attrNames effects)
            ) (out.onEvent or { })
          )
        )
        [
          {
            branch = "main";
            tag = null;
          }
          {
            branch = null;
            tag = "v1.0.0";
          }
        ]
    );

  planted =
    { tag, ... }:
    {
      onPush.default.outputs.effects = if tag == null then { push = null; } else { tag = null; };
      onSchedule.nightly.outputs.effects.schedule = null;
      onEvent.pull_request.event = null;
    };
in
{
  perSystem =
    { pkgs, ... }:
    {
      checks.effects-off =
        assert lib.assertMsg (
          effectsOf planted == [
            "onPush.default.push"
            "onSchedule.nightly.schedule"
            "onEvent.pull_request.event"
            "onPush.default.tag"
          ]
        ) "effects-off: it does not see an effect of each kind";
        # A flake with no module for effects has no `herculesCI` at all.
        pkgs.runCommand "effects-off" { found = effectsOf (config.flake.herculesCI or (_: { })); } ''
          if [ -n "$found" ]; then
            echo "a build server would run these effects: $found" >&2
            echo "define no effects here, deployment runs from the monorepo; see modules/checks/effects-off.nix" >&2
            exit 1
          fi
          touch $out
        '';
    };
}
