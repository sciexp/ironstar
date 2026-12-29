# ironstar-session

`ironstar-session` holds the rules of authentication and authorization as functions without I/O: four aggregates, and the decisions that surround an OpenID Connect sign-in.
[`ironstar-door`](../ironstar-door/README.md) is the shell that calls them; it does the HTTP, the cookies and the storage.

The rules are apart from the shell for the reason given in [`../README.md`](../README.md): a function without I/O can be run on the same cases as its counterpart in the Lean specification.
That matters more here than elsewhere, because these are the rules whose faults let somebody in: whether an ID token is accepted, whether an answer from the provider belongs to this browser, whether a key still opens.
For an ID token the door has no second copy of such a decision: `server.rs` checks the signature and hands the claims to `Token::check`.
Two judgments are in the door and so outside the comparison with the specification: an ID token with an empty `sub` is refused there, and so is a logout token past its `exp`, which `SignedOut` does not carry.
The session's `decide` and `evolve` emit `tracing` spans and one debug event, and do nothing else beside computing.

The crate is named for one of its four aggregates.

## The four aggregates

Each is a `Decider`, as described in [`../README.md`](../README.md).

| Kind of stream | One stream per | Decider | Commands | Events | State |
|---|---|---|---|---|---|
| `Session` | session id | `session_decider` | `Create`, `Refresh`, `Invalidate` | `Created`, `Refreshed`, `Invalidated` (final), `Expired` (final) | `SessionState`: `NoSession`, `Active`, `Expired`, `Invalidated` |
| `Account` | account at the provider: issuer, a blank, subject | `link_decider` | `Link`, `Unlink` | `Linked`, `Unlinked` | `Option<UserId>`, the owner |
| `Rights` | person | `right_decider` | `Give`, `Take` | `Given`, `Taken` | `Vec<Right>` |
| `Key` | SHA-256 of the key's text | `key_decider` | `Make`, `End` | `Made`, `Ended` (final) | `Key`: `None`, `Made`, `Ended(person)` |

What each stream boundary buys:

- One stream per account means that two first sign-ins with the same account at the same moment cannot make two people: the second `Link` is decided on what the first stored and is refused, and the door reads again.
- One stream per person for rights, and a separate one per account, means that a right is decided without knowing the accounts and the reverse. In return, a decider cannot keep a rule across streams: `Giver`, the witness that somebody holds `GiveRights`, is made from rights read before the command, and the door reads them again inside the transaction that stores the change, without the events of the change itself. `LinkCommand::Unlink` likewise cannot know whether it is the person's last account; the door reads the person's other accounts inside the transaction that unlinks.
- `Ended` and `Invalidated` are final events, so the event store refuses any further event on such a stream.

Departures from what the names suggest:

- `Refresh` and `Expired` are in the rules and nothing uses them. The door never sends `Refresh`, so a session lasts `LASTS`, 12 hours, from its creation. No code writes `Expired`; `SessionState::user_at(now)` treats an active session past `expires_at` as nobody, whether or not anything was written. The specification has a command `expire` that writes it; the Rust has no such command, and the case generator leaves it out, so the comparison does not cover it.
- `evolve` of the session and of the key end in a catch-all arm that returns the state unchanged, so an event that does not fit its state is ignored. For a new event variant the compiler demands an arm in the functions that name it (`aggregate_id`, `event_type_name`, `identifier`, `event_type`) and none in `evolve`.
- `SessionId::new()` and `UserId::new()` draw a random UUID. The deciders do not call them; ids and times come in with the command.
- `Unlinked` sets the owner back to none, so an account that was given up can be linked to another person.

## The rules around a sign-in

These are plain functions and methods, not deciders, because nothing of them is stored as an event.

| Item | Decides |
|---|---|
| `Token::check(trusted, asked, now)` | whether the claims of an ID token, whose signature the caller has verified, are accepted: `iss` equals the configured issuer, `aud` is exactly the one client id, `nonce` equals the one stored with the request, `exp` is in the future. For a re-authentication (`Purpose::Prove`) also: `amr` contains `mfa`, and `auth_time` lies between the start of the request and one minute after `now` (`Token::AHEAD`). Returns the `Account`. |
| `take_back(kept, browser, state, now)` | whether a callback belongs to a pending request: the `state` is known and is removed whatever follows, the browser's cookie equals it, and the request is not older than `Asked::LASTS` (10 minutes) for a sign-in or `Asked::PROOF_LASTS` (2 minutes) for a link or a proof |
| `Purpose::link_to`, `Purpose::proved` | whom a new account is linked to, only if that person is still signed in; for which pending change a proof counts, only if the account belongs to the person who asked |
| `who_came(owner, link_to, fresh)` | which person an authenticated account is: its owner, the person it is to be linked to, or a new one |
| `held(named, accounts, written)` | the rights of a person: both, if one of the accounts is the one named in the settings, else what the log says |
| `entry(session, now, rights_of)` | the answer of the guard: `Entry::SignIn`, `Entry::NoRight(person)` or `Entry::In(person, rights)` |
| `SignedOut::is_for`, `SignedOut::ends` | whether a back-channel logout token is one for this client: the logout event, no `nonce`, a subject or a session id, the issuer, and an audience that contains the client id, where an ID token needs exactly the one. And which sessions it ends: those of the named subject, and of the provider's session id if it names one; a session whose ID token named no provider session is ended by any token that names its subject |
| `own_page(path)` | the return path after sign-in, reduced to `/` unless it begins with one `/`, is not `//` or `/\`, and has no character below U+0020 |
| `Key::guest(hash, now, may_enter)` | whom a key lets in: its person, while the key is made, its end has not passed, and both facts of `MayEnter` hold: the person has `Use` now and has not lost it since the key was made. The caller computes `MayEnter`; the door sets it to "has, never lost" for the person named in the settings |
| `what_it_has(declared, scope)` | what a key has of the rights that the program declares now, each with its `Tick`. `Scope::All` gives every declared right except those with `Tick::OwnOnly`, and none that is not declared. `Scope::Only` stays as it is. The door replaces the stored scope of a key by this one before it asks `may` |
| `may(person, way, command, needs)` | whether a command may be given by this `Way`. On a page every right of the program is granted, a proof counts only for the command it was given for, and only its owner ends a key. By a key only what its `Scope` has, and never what needs the page, a proof, or ends a key |

`Token::check` does not verify a signature and does not look at `iat`, `azp` or `acr`.
The meaning of `mfa` in `amr` differs between providers; the comment on `Token::how` says that at some it states only that the account has a passkey.

## Stored form

The events are stored as JSON with a `type` tag.
`LinkEvent`, `RightEvent`, `KeyEvent`, `Scope` and `Account` reject unknown fields when read; `SessionEvent` does not.
The reason is given beside `KeyEvent`: a program that silently dropped a field written by a newer version could let a key do more than it may.
The test `a_field_that_is_not_known_is_not_dropped` in `tests/key_cases.rs` adds a field to every variant of these events except `RightEvent::Taken` and requires the read to fail.
`Right` is stored as `use` and `giveRights`.
The rules for changing a stored event are in [`../README.md`](../README.md#a-new-stored-column).

## What is established

| What | Check | Evidence |
|---|---|---|
| Properties of the rules for every input, such as `takeBack_once` (an answer is taken once), `Token.check_ok` (only what the trusted provider said to this client, for this request, is accepted), `Session.ended_stays`, `Key.person_may`, `nothing_after_end` and `Scope.all_never_own` ("everything" never has a right that takes its own tick) | theorems in `spec/Ironstar/DoorLaws.lean`, `SessionLaws.lean` and `KeysLaws.lean` | Proved, about the Lean definitions |
| A wrong definition of these rules in the specification is noticed | the `broken` lines for `DoorTried`, `SessionTried` and `KeysTried` in `spec/check.sh` | Tested, about the Lean definitions |
| The Rust answers as the specification does | `answers_as_the_lean` in `tests/session_cases.rs`, `tests/door_cases.rs` and `tests/key_cases.rs`, on the committed files `session-cases.jsonl`, `door-cases.jsonl` and `key-cases.jsonl` | Open: no fault is planted in the Rust |

The case files are enumerations, not samples.
`door-cases.jsonl` has 3,783 cases, of which 2,160 are ID tokens against `Token::check`, 432 logout tokens, and the rest rights, links, callbacks, return paths and the guard's answer.
`key-cases.jsonl` has 1,618 and `session-cases.jsonl` 2,334.
Nothing is proved about the Rust, and the signature check, the cookies and the HTTP are outside this comparison; they have the tests named in [`ironstar-door`](../ironstar-door/README.md#threats).

To change a rule, start in `spec/Ironstar/Session.lean`, `Door.lean`, `People.lean` or `Keys.lean` and follow [`../README.md`](../README.md#a-new-command-or-a-new-rule-in-an-existing-aggregate).
What nothing guards there holds here too; in particular a new field of `Token` or `SignedOut` that the case generator never varies is compared on nothing.
