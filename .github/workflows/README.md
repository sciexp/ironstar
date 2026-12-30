# The GitHub workflows

None of the five workflows in this directory builds or tests ironstar.
The tests of the code are the checks of the Nix flake, which [`../../modules/README.md`](../../modules/README.md) lists, and no workflow runs them.
The files expect another service to do that: [`../mergify.yml`](../mergify.yml) requires the commit statuses `nixbot/nix-eval` and `nixbot/nix-build`, and [`../../nixbot.toml`](../../nixbot.toml) tells [nixbot](https://github.com/Mic92/nixbot), a build service for Nix flakes, to evaluate `checks.x86_64-linux`.
Whether such a service reports on this public repository cannot be read from the files.
ironstar is developed in a private monorepo; [`../renovate.json`](../renovate.json) says that its dependencies are updated there and switches Renovate off.
The rules by which it would work here stand ready in [`../../modules/lib/renovate-rules.json`](../../modules/lib/renovate-rules.json).
A new version of a crate or an npm package is taken once it is three days old.
Renovate itself looks only at the age of the crates in `Cargo.toml`; the crates that come along with them are held to the same age by cargo, from version 1.100 on, because the rules pass the age to it.
An older cargo takes those at any age, and no version of cargo looks at the age of a crate from git.
For npm, the `bunfig.toml` beside each `bun.lock` makes bun wait as long, also for the packages that only come along.

So the one check that the files here give a pull request is `check-fast-forward`, the job of the workflow "PR Check Fast-forward".
Where nixbot builds this repository, it holds a pull request from outside until somebody approves it.
**Never press Approve there: the approval holds for all later commits of the pull request, not only for the one you read.**
A maintainer reads the commit and takes it into the monorepo, where the checks run on what was read; from there it is published here with its author's name.

To know whether a change passes, run `just nix check` in the development shell, or build the single check you touched as the modules page shows.

## What runs

| File | Starts on | Does | Needs |
|---|---|---|---|
| `pr-check.yaml` | a pull request opened, reopened or updated | runs the action `sequoia-pgp/fast-forward` with `merge: false` and `comment: on-error` | nothing to set |
| `pr-merge.yaml` | every comment on an issue or pull request, new or edited; the job runs if the comment is on a pull request and its text contains `/fast-forward` anywhere, in a quotation too | the same action with `merge: true` | the variable `FAST_FORWARD_ACTOR` and the secret `FAST_FORWARD_PAT`, which the workflow puts into the environment as `GITHUB_ACTOR` and `GITHUB_TOKEN` |
| `labeler.yml` | a push to `main` | runs `crazy-max/ghaction-github-labeler` on [`../labels.yml`](../labels.yml) with `skip-delete: true` | nothing to set |
| `update-flake-inputs.yaml` | Mondays at 03:00 UTC, by hand, or called from another workflow | makes a token for a GitHub App, checks out with it, and runs `mic92/update-flake-inputs` with the label `flake-update`, sign-off, and auto-merge only if the input `auto_merge` is set | the secrets `FLAKE_UPDATER_APP_ID` and `FLAKE_UPDATER_PRIVATE_KEY` |
| `release.yaml` | by hand only; the trigger on pushes to `main` is commented out under the line "DISABLED" | runs semantic-release inside `packages/docs`, as a dry run unless you clear the input `dry-run` | nothing to set |

`pr-merge.yaml` itself does not restrict who may write `/fast-forward`.
`../mergify.yml` configures merge queues as a second way to merge; Mergify acts only where its GitHub App is installed.

## What is switched off

Releases on a push, as the table says, and Renovate (`"enabled": false` in `../renovate.json`).
Nothing here deploys: no workflow does, and the flake defines no effect, which is a script that nixbot runs after a push.
The check `effects-off` keeps it that way.

## A fork

A fork gets the five workflows and none of the settings.

| To have | Set in the fork |
|---|---|
| the fast-forward check on pull requests | nothing |
| `/fast-forward` | the variable `FAST_FORWARD_ACTOR` and the secret `FAST_FORWARD_PAT` |
| weekly updates of the flake inputs | a GitHub App of your own and its two secrets; otherwise disable the workflow |
| your own issue labels | edit `../labels.yml` or disable `labeler.yml`: it runs on every push to `main` and writes the labels of that file into the fork |
| the checks of the code on each pull request | nothing here provides them: run `just nix check` yourself, or connect a service that builds `checks.x86_64-linux` |

GitHub does not run scheduled workflows in a fork until its owner enables them; that is GitHub's rule and was not tried on this repository.

[`../../vars/shared.yaml`](../../vars/shared.yaml) holds secrets, encrypted with [sops](https://github.com/getsops/sops) for the two age keys in `../../.sops.yaml`: a Cachix token and cache name, a GitGuardian key, a Cloudflare token and account, which nothing uses any more, an age key, and the two secrets of the flake updater.
A fork cannot decrypt it, and `just secrets bootstrap` does not start a new one there: with real keys in `.sops.yaml` and the file present, the recipe adds a key and encrypts the existing file again, which needs a key that can already read it.
A fork can leave the file alone: no step of the present workflows reads it, and the four values that are used, the two of the flake updater and the two for `/fast-forward`, are set by hand in GitHub.

Of the two binary caches named in `../../flake.nix`, one belongs to the nix-community project and the other to the authors; a fork reads both like anyone else and writes to neither.
