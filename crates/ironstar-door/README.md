# ironstar-door

A program that others can reach over the network should not let everybody in.
This crate sends people to a sign-in server. Before each page and each command it asks who somebody is and whether he may use the program.
It has the pages for signing in, for giving rights, and for keys, which people make for their programs.
The program [ironstar](../ironstar/README.md) uses it. So can any other program in Rust that keeps its data in [ironstar's log](../ironstar-event-store/README.md).

The rules are specified in [Door.lean](../../spec/Ironstar/Door.lean) and [People.lean](../../spec/Ironstar/People.lean), and [ironstar-session](../ironstar-session/README.md) has them in Rust. The [overview of the crates](../README.md) shows where this crate belongs.

## What a program gives

A `Door` holds:

- `people`: the database, and the account that always has every right;
- `server`: the sign-in server, with the name and the secret by which it knows the program;
- `address`: where browsers find the program;
- `name`: what the program is called on these pages and in the names of its cookies;
- `look`: how a page looks around its content;
- `rights`: what a [key](#keys) of the program can be allowed.

Two programs on one host need different names, so that neither takes the cookies of the other.

When the pages load Datastar, the boxes for the rights of a new key follow each other. Ticking "everything" ticks the others, and unticking one of them unticks "everything". Without Datastar the form works all the same.

The program needs a client of its own at the sign-in server, because two programs with one client would accept each other's tokens.

The database needs the tables of [ironstar-event-store](../ironstar-event-store/README.md) and [ironstar-session-store](../ironstar-session-store/README.md).

## A program without signing in

Without signing in, everybody who reaches the program is the one local person, who may do everything. So it has to listen on its own machine only, and shows that with `Local::at(<the address it listens at>)`, which fails for any other address.

## Programs on one host

Browsers send the cookies of a host to every port of it. Programs that share a host name could therefore use each other's sessions, if one of them wanted to. A program that one would not trust with that gets a host name of its own.

## Keys

A person makes a key on `/keys`, after he has proved anew who he is, and gives it to a program. Whoever shows it, in the header `Authorization: Bearer …`, is that person, as far as the key goes. What a key can be allowed is the program's to say: `rights` of the `Door`, each with a name that the log keeps permanently. Without any the program has no keys. The rules are in [Keys.lean](../../spec/Ironstar/Keys.lean).

Every `page` of the list below refuses keys, even where its handler asks for nobody. `read` and `command` are open to keys too, and each says what a key needs for it. That is a right of the program, or a check of `Guest::key` by the program's own rules.

A proxy in front of the program must not add a header `Authorization` of its own. If it does, every request behind the door counts as one by a key and gets 401.

`Guest::actor` tells the log for whom it writes. When somebody came by a key, the step that writes reads the key again. So a key that has ended cannot write any more.

The database needs the second of the `TABLES` too, which holds when a key was last used.

An open page has to ask `Guest::may_stay` or `Guest::still`, at least every 30 seconds.

After a key has ended, every new request by it is refused. A command that is under way can no longer write, and a stream that the key has open ends when it next asks. A run or a query that was asked for with the key goes on, and belongs to the key's person.

Whoever loses the right to use the program loses his keys permanently: they do not open again even if he gets the right back. The account in the settings always has that right. If the settings name another account, the person of the first one has only the rights that were given at `/people`. Without the right to use the program, his keys let nobody in. They do again if his account is named again, or if he is given that right. The page shows him his keys whenever he can come in, and he can end them there.

## What it gets

- `List`: all that the program answers behind the door, and the only way to put something behind it.
- `open_routes`: `/sign-in`, `/callback`, `/sign-out` and `/you`, which everybody reaches, and `/sign-out/server`, where the sign-in server says that somebody has signed out.
- `guest_routes`: `/people`, where rights are given, and `/keys`, if the program has keys. They stand behind the entrance by themselves.
- `own_pages_only`: a layer that belongs around the whole program.
- `Mine<S>`: a state of the program that belongs to the guest who asks.

In a `List`, a `page` is for people, a `read` is for keys too, and a `command` also has a name. `router` makes the routes, each behind the entrance, and `commands` says which commands there are. Every handler learns who asks, as a `Guest`. Without signing in the guest is the one local person.

`own_pages_only` refuses a change that a page of another site asks for in the name of whoever looks at that page. It also refuses requests that name the program by a host name that is not its own. Only paths that begin with `/health` answer under any name.

The smallest program with this door is in the test `another_program_has_the_same_door` of [ironstar](../ironstar/tests/all/sign_in.rs).

## The kept log

`tests/kept_log.sql` is a log that the program wrote once. The test reads from it who may do what. If it fails, the form of what is kept has changed, and people would lose their rights or their sessions.
