set working-directory := '..'

import 'common.just'

[default]
[private]
list:
    @just --list release

[doc('Say which version a merge of this branch into the target would release')]
preview target="main" package="":
    {{ nix_cmd }} run --no-warn-dirty .#preview-version -- {{ target }} {{ package }}

[doc('Let semantic-release say what it would do for the documentation site')]
[working-directory('packages/docs')]
dry-run:
    bun run test-release
