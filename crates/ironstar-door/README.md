---
title: ironstar-door
---

# ironstar-door

Signing in with a sign-in server, and who may come in, for any program that keeps its data in the log of ironstar.

What it decides is written in [Door.lean](../../spec/Ironstar/Door.lean) and [People.lean](../../spec/Ironstar/People.lean) and realized in [ironstar-session](../ironstar-session/README.md). This crate asks these rules of the log, speaks with the sign-in server, and has the pages.
See the [crate DAG](../README.md) for how it fits in.

## What a program gives

A `Door` holds:

- `people`: the database, and the account that always has every right;
- `server`: the sign-in server, with the name and the secret by which it knows the program;
- `address`: where browsers find the program;
- `name`: what the program is called on these pages, and in the names of its cookies, so that two programs on one host do not take each other's;
- `look`: how a page looks around its content.

The database needs the tables of [ironstar-event-store](../ironstar-event-store/README.md) and [ironstar-session-store](../ironstar-session-store/README.md).

## What it gets

- `guard` stands before the program's own pages. Each of them then learns the `Guest`: who asks. Without a door the guest is the one local person, and the program has to listen on its own machine only.
- `open_routes`: `/sign-in`, `/callback`, `/sign-out`, and `/you`, which everybody reaches.
- `guest_routes`: `/people`, where rights are given. They belong behind `guard`.
- `Mine<S>`: a state of the program that belongs to the guest who asks.

The smallest program with this door is in the test `another_program_has_the_same_door` of [ironstar](../ironstar/tests/sign_in.rs).

## What stays readable

`tests/kept_log.sql` is a log that the program wrote once. The test reads from it who may do what. If it fails, the form of what is kept has changed, and people would lose their rights or their sessions.
