set working-directory := '..'

import 'common.just'

[default]
[private]
list:
    @just --list e2e

[doc('Build and start the program, and press what there is to press; arguments go to Playwright')]
[positional-arguments]
test *args:
    bunx playwright test "$@"

[doc('The same tests in the window of Playwright')]
ui:
    bunx playwright test --ui
