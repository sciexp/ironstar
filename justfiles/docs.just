set working-directory := '..'

import 'common.just'

[default]
[private]
list:
    @just --list docs

[doc('Serve the site while you write')]
[working-directory('packages/docs')]
dev:
    bun run dev

[doc('Build the site')]
[working-directory('packages/docs')]
build:
    bun run build

[doc('Build the site and serve it as Cloudflare would')]
[working-directory('packages/docs')]
preview:
    bun run preview

[doc('Lint without changing anything')]
[working-directory('packages/docs')]
lint:
    bun run lint

[doc('Lint, format, and repair what can be repaired')]
[working-directory('packages/docs')]
fix:
    bun run check:fix

[doc('Look for broken links')]
[working-directory('packages/docs')]
linkcheck:
    bun run linkcheck

[doc('Run the unit tests and the browser tests')]
[working-directory('packages/docs')]
test:
    bun run test

[doc('Run the unit tests')]
[working-directory('packages/docs')]
test-unit:
    bun run test:unit

[doc('Run the browser tests')]
[working-directory('packages/docs')]
test-e2e:
    bun run test:e2e

[doc('Run the unit tests again at each change')]
[working-directory('packages/docs')]
test-watch:
    bun run test:watch

[doc('Run the browser tests in the window of Playwright')]
[working-directory('packages/docs')]
test-ui:
    bun run test:ui

[doc('Measure what the unit tests cover')]
[working-directory('packages/docs')]
test-coverage:
    bun run test:coverage

[doc('Upload a preview of the site to Cloudflare, with uncommitted changes to tracked files, under the name of the branch')]
deploy-preview branch="":
    sops exec-env vars/shared.yaml 'nix run .#deploy-sites -- ironstar-docs preview {{ branch }}'

[doc("Put this commit's site into production: the preview if there is one, else a new build")]
deploy-production:
    sops exec-env vars/shared.yaml 'nix run .#deploy-sites -- ironstar-docs production'

[doc('List the versions at Cloudflare')]
[working-directory('packages/docs')]
versions limit="10":
    sops exec-env ../../vars/shared.yaml "bunx wrangler versions list --limit {{ limit }}"

[doc('List the deployments at Cloudflare')]
[working-directory('packages/docs')]
deployments:
    sops exec-env ../../vars/shared.yaml "bunx wrangler deployments list"

[doc('Follow the logs of the site at Cloudflare')]
[working-directory('packages/docs')]
tail:
    sops exec-env ../../vars/shared.yaml "bunx wrangler tail"

[doc('Generate the types of the Cloudflare worker')]
[working-directory('packages/docs')]
types:
    bun run cf-typegen --include-runtime=false

[doc('Draw the event models in docs/notes/event-modeling/d2 as SVG, into rendered/ beside it')]
[working-directory('docs/notes/event-modeling')]
diagrams:
    mkdir -p rendered
    fd . d2 -e d2 -x d2 --layout=elk {} rendered/{/.}.svg
