set working-directory := '..'

import 'common.just'

[default]
[private]
list:
    @just --list bun

datastar_version := "v1.0.0-RC.7"
datastar_bundles := "https://cdn.jsdelivr.net/gh/starfederation/datastar@" + datastar_version + "/bundles"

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

[doc('Download Datastar, in the version named in this file, to web-components/vendor')]
datastar:
    curl -fsS --create-dirs -o web-components/vendor/datastar.js {{ datastar_bundles }}/datastar.js
    curl -fsS --create-dirs -o web-components/vendor/datastar.js.map {{ datastar_bundles }}/datastar.js.map
