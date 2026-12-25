set working-directory := '..'

import 'common.just'

[default]
[private]
list:
    @just --list bun

[doc('Install the packages of the workspace')]
install:
    bun install

[doc('List packages with newer versions, without Playwright, which follows the flake')]
outdated:
    bun outdated --recursive '!playwright' '!@playwright/test'

[doc("Raise every package to its latest version, keep Playwright at the flake's, and write bun.lock and bun.nix")]
update:
    ./scripts/bun-update.sh

[doc("Say whether the packages of Playwright have the flake's version")]
playwright-check:
    ./scripts/playwright-version.sh check

[doc("Give the packages of Playwright the flake's version")]
playwright-pin:
    ./scripts/playwright-version.sh pin

[doc('Write the vendored file of Datastar, in the pinned release or in another: `just bun datastar latest`')]
datastar release='':
    nix run .#datastar -- fetch {{ release }}
