# crate2nix-rebuild-cost

`crate2nix-rebuild-cost` shows what a change costs in a Rust workspace that crate2nix builds. `crate2nix-rebuild-cost again` deletes the builds of the workspace's own crates and of all that is made from them, builds them again and gives the time; dependencies stay. It deletes from the store that everybody on the machine shares, only what no root holds, and with it the links by which the evaluator iets keeps such results for whoever ran it; others who work on the project then build its crates once more. `again --dry-run` lists all that first. `crate2nix-rebuild-cost changed` builds the checks as the files are now, lists what had to be built, and compares the crates among it with the edited ones and their users in `Cargo.toml`.

A project switches it on by importing `flakeModules.crate2nix-rebuild-cost`. It has no options.
It needs the crates of `Cargo.toml` as builds of crate2nix among the flake's checks, and nothing else.
What follows `--` is given to nix when it reads the flake, for a project whose flake needs options to be evaluated: `crate2nix-rebuild-cost changed -- --override-input library path:../library`.
