# justfile-lint

`justfile-lint` holds a project's justfile to one form. Two checks: `justfile-lint-recipes`, that the root justfile only imports and names modules and that each recipe is a call and not a program; and `justfile-lint-references`, that every `just` and `make` command named in the project's texts exists. Each first has to find the faults planted in its fixture.

A project switches it on by importing `flakeModules.justfile-lint` and setting `justfile-lint.root`, the directory with its justfile, and `justfile-lint.scan`, the files and directories whose texts are read for commands.
A recipe that has to be more than a call is named in `justfile-lint.exceptions`, with the hash of its body, which the check prints, and the reason.
A command in a text that names no recipe on purpose is named in `justfile-lint.allowances`, with the file and the reason.
