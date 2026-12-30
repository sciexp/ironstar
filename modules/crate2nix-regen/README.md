# crate2nix-regen

`crate2nix-regen` keeps the `Cargo.nix` that [crate2nix](https://github.com/nix-community/crate2nix) generates in agreement with the manifests and with `Cargo.lock`.
`nix run .#crate2nix-regen` writes `Cargo.nix`, and the SHA-256 sums of all the files it was made from to `cargo-nix.sum`.
The check `crate2nix-regen` compares those sums. It fails when a manifest, the lock or `Cargo.nix` itself was changed without the program, and when a file came or went that Cargo finds by its place: a README, `build.rs`, a program, a test, an example or a benchmark. It names the command to run.

The program does not change `Cargo.lock` and stops when it does not fit the manifests; let Cargo bring it up to date first.

Cargo's configuration can name programs that Cargo starts, and crate2nix's settings can name Nix code. The program takes both from the flake it was built from and passes over those in the directory it is started in, so the program of a commit you trust can run on the files of a branch you do not trust yet. `nix run .#crate2nix-regen` in that branch is another matter: it runs what the branch's own flake gives.

A project switches it on by importing `flakeModules.crate2nix-regen` and setting `crate2nix-regen.root`.
It takes crate2nix from the flake's input of that name. `perSystem.crate2nix-regen` names another one, the cargo to use, and the treefmt that formats the new file; where the project imports treefmt-nix, its treefmt is used.
`crate2nix-regen.command` is what the failing check tells people to run.

Where the workspace uses crates that lie beside it in the same git repository, `crate2nix-regen.besides` names their workspace, and their manifests and files by place are compared too:

```nix
crate2nix-regen.besides."../library".source = inputs.library;
```

crate2nix has a check of its own that generates the file again and compares it. Prefer it where no dependency comes from git: with such a dependency it needs a build during evaluation, and it does not allow the file to be formatted.
