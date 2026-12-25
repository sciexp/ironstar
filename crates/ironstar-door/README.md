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
- `look`: how a page looks around its content. When it loads Datastar, the boxes for the rights of a new key tick one another; without it the form works all the same.

The database needs the tables of [ironstar-event-store](../ironstar-event-store/README.md) and [ironstar-session-store](../ironstar-session-store/README.md).

- `server` needs a client of its own at the sign-in server, not that of another program: two programs with one client would accept each other's tokens.

## A program without signing in

Then everybody who reaches it is the one local person, who may do everything. So it has to listen on its own machine only, and shows that with `Local::at(<the address it listens at>)`, which fails for any other address.

## Programs on one host

Browsers send the cookies of a host to every port of it. Programs that share a host name could therefore use each other's sessions, if one of them wanted to. A program that one would not trust with that gets a host name of its own.

## Keys

A person makes a key on `/keys`, after his passkey, and gives it to a program. Whoever shows it, in the header `Authorization: Bearer …`, is that person, as far as the key goes. What a key can be allowed is the program's to say: `rights` of the `Door`, each with a name that stays in the log for good. Without any the program has no keys. The rules are in [Keys.lean](../../spec/Ironstar/Keys.lean).

- A key gets no `page` of the list below, also where its handler asks for nobody. What is there for keys too, `read` and `command`, takes with it what a key needs: a right of the program, or that the program's own rules ask `Guest::key`.
- A proxy in front of the program that adds a header `Authorization` of its own makes every request one by a key, and each gets 401.
- `Guest::actor` tells the log for whom it writes. By a key, the key is read again in the step that writes, so nothing is written by it after its end.
- The database needs the second of the `TABLES` too, for when a key was last used.
- An open page has to ask `Guest::may_stay` or `Guest::still`, at least every 30 seconds.

- Ending a key stops what comes, and not what has begun: a run or a query that it has asked for goes on as its person's.
- Whoever loses the right to use the program loses his keys for good. The account in the settings always has that right. If the settings name another one, the keys of the first let nobody in, and do again if he is named again; the page shows them whenever he can come in, and he can end them there.

## What it gets

- `List`: all that the program answers behind the door, and the only way to put something behind it. `page` is for people, `read` for keys too, and `command` has a name besides. `router` makes the routes, each behind the entrance, and `commands` says which commands there are. Every handler learns the `Guest`: who asks. Without signing in the guest is the one local person.
- `open_routes`: `/sign-in`, `/callback`, `/sign-out`, and `/you`, which everybody reaches.
- `guest_routes`: `/people`, where rights are given, and `/keys`. They stand behind the entrance by themselves.
- `own_pages_only` belongs around the whole program. It refuses what a page of another site asks for in the name of whoever looks at it, and any name of the program that is not its own.
- `Mine<S>`: a state of the program that belongs to the guest who asks.

The smallest program with this door is in the test `another_program_has_the_same_door` of [ironstar](../ironstar/tests/all/sign_in.rs).

## What stays readable

`tests/kept_log.sql` is a log that the program wrote once. The test reads from it who may do what. If it fails, the form of what is kept has changed, and people would lose their rights or their sessions.
