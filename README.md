# ironstar

A web application in Rust for looking at scientific data. Every change is kept as an event in one file, by Turso, pages are rendered on the server and stay current by themselves ([Datastar](https://data-star.dev)), and tables lie in [Lance](https://lance.org) and are queried with SQL ([DataFusion](https://datafusion.apache.org)). What it decides is specified in [Lean](spec/README.md). The specification prints cases, a command and what has to follow from it, and the tests of the Rust play them.

It is at its beginning. Today it shows a to-do list, which tries the way from a command to an event to the page; data that may be used, as a chart; and what a program of your own computes from them, as a table.

<picture>
  <source media="(max-width: 600px)" srcset="spec/flows/todo-1.narrow.svg">
  <img src="spec/flows/todo-1.svg" alt="Four steps of a to-do list. A person creates &quot;Buy milk&quot; and &quot;Walk the dog&quot;, says that the first is done, and deletes the second. Below each step stand the event written in the log, the answer, and what the page then shows.">
</picture>

This picture is not drawn by hand: the specification plays the steps and draws them, and a check compares the picture with it. There are more [in the specification](spec/README.md#flows).

## Start it

With [Nix](https://nixos.org/download) and flakes, on Linux (x86_64) or a Mac with Apple silicon:

```sh
nix run github:sciexp/ironstar
```

Then open <http://localhost:3000/todos>. Nix asks whether it may use the caches that ironstar names. With yes it downloads what they hold; with no, or where they hold nothing, it compiles everything, which took half an hour to an hour on our machines. The data lies in `data/` in the folder where you started it. Ctrl-C ends it.

## Who may use it

Started as above it asks nobody who he is, so it listens on its own machine only and refuses to start where others reach it. With a server for signing in (OpenID Connect) everybody has his own entries, and somebody new may do nothing until he is given the right. [Signing in](crates/ironstar/README.md#signing-in) says how to set it up.

## What is missing

- **Being open to everybody.** Signing in has not been tried in public, and nothing limits how often it is begun. Until both are done let only a network of your own reach ironstar.
- **Working together.** A workspace has one owner; others can read it once it is public, and change nothing.
- **Data.** ironstar comes without any, and no page takes a file: a small program of your own brings a table in. [A first table](crates/ironstar/README.md#a-first-table) shows one.
- **A limit on a single costly query.** Whoever asks has an answer after 60 seconds at the latest, but one call of a function can go on computing after that and use much memory. The limits do not make it safe to let strangers ask.
- **Versions.** There are none yet. Name a commit if you build on it.

## Work on it

```sh
nix develop   # or direnv allow
just          # the areas; `just rust` lists the recipes of one
just rust serve
```

`just nix check-fast` runs every check. Each crate is a build of its own, so a change builds the crate it is in and those that use it, and no dependency: `just nix changed` shows which, and `just nix recheck` builds all of ironstar's own crates again and gives the time. The crates are described in [crates/](crates/README.md), and the [guides](https://docs.ironstar.scientistexperience.net) cover the tools around them; parts of the guides are older than the program.

This repository is published from another one, in which ironstar is developed.

One test runs in no check, because it needs a machine with KVM: it cuts the power at a hundred moments and looks whether everything that was answered is there. Nothing runs it by itself. Run it after every change to the log (`crates/ironstar-event-store`), to how the database is opened (`crates/ironstar-database/src/lib.rs`) or copied (`copy.rs`), and after a new version of Turso, and write the result here:

```
nix build .#legacyPackages.x86_64-linux.power-cut
```

Last run: 25 December 2026, Turso 0.9.0-pre.10. 100 cuts, nothing lost. Both controls lost something in 20 of 20 cuts, as they have to. The commit "say when to run the power-cut test, and how it ended last" of that day wrote this down.

**That was before two changes to what it tests, so it says nothing about the present state:** "refuse an event of a form that the program does not know" (25 December) changed the log, and "compile on the pinned nightly" (26 December) the database.

## Licence

[Apache License 2.0](LICENSE). Files from others keep theirs: [THIRD-PARTY.md](THIRD-PARTY.md).
