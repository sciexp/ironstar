set working-directory := '..'

import 'common.just'

[default]
[private]
list:
    @just --list spec

[doc('Type-check the Lean specification')]
[working-directory('spec')]
build:
    lake build

[doc('Try it, plant faults in it, and compare it with the Rust; `source` or `faults` does one of the two')]
[working-directory('spec')]
check part="both":
    ./check.sh {{ part }}
