# ironstar-door

`ironstar-door` is authentication and authorization for an axum program that keeps its state in the event log of [`ironstar-event-store`](../ironstar-event-store/README.md).
It is a relying party for OpenID Connect (authorization code flow with PKCE), keeps browser sessions, gives and takes two rights, issues API keys, and puts a guard in front of every route that the program enters in its route table.

Three decisions shape it, and each answers a way in which such code usually fails.

- A route is added and nobody remembers to protect it.
  So the program fills a route table, `List`, and the router is made from that table with the guard on every entry.
- Nobody can say afterwards who was allowed to do what, and when.
  So sessions, rights, the links between a person and an account at the provider, and API keys are event streams in the same log as everything else.
  One thing is not in the log: the administrator named in the settings has every right without an event.
- A session left open for a minute, or a stolen cookie, becomes access that lasts.
  So changing a right, linking or unlinking an account, and making an API key each need a new login at the provider, in which the provider must state multi-factor authentication.

The rules, including the validation of an ID token, are functions without I/O in [`ironstar-session`](../ironstar-session/README.md); the tables for what must not stay in a log are in [`ironstar-session-store`](../ironstar-session-store/README.md).
[`../README.md`](../README.md) gives the established terms for `Principal` (whoever has signed in, or whose API key was accepted), `Mine<T>`, `List`, `KeyNeeds`, `Actor` and `CameBy`, and the toolchain a dependent needs.

Sign-in works against a made-up provider in the tests, and `ironstar` uses it behind nginx and Caddy, with Rauthy as the provider, in a private network.
It has not run on a server open to the internet.
Nothing limits how often a sign-in can be started.

## Usage

```rust
// A sketch; error handling is left out.
const RIGHTS: &[KeyRight] = &[KeyRight {
    name: "read",               // goes into the log and stays there
    says: "Read the notes.",    // beside the checkbox on /keys
    short: "read the notes",    // the same after "to"
    tick: Tick::Set,            // ticked in the form for a new key, and in "everything"
}];

database
    .bring_up_to_date(&[
        /* the scripts the program has run so far, in their order */
        EVENTS_MIGRATION_SQL,
        NO_REPLACE_MIGRATION_SQL, // refuses INSERT OR REPLACE on the events
        ironstar_door::TABLES[0], // sessions and pending authorization requests
        ironstar_door::TABLES[1], // last use of API keys
    ])
    .await?;

let entrance = match SignIn::read("MYAPP", |name| std::env::var(name).ok())? {
    Some(settings) => Entrance::SignIn(Arc::new(
        settings.door(&database, Name::new("myapp"), layout, RIGHTS)?,
    )),
    None => Entrance::Local(Local::at(listen.ip())?),
};
let own_name: Option<Arc<str>> = match &entrance {
    Entrance::SignIn(door) => door.host().map(Arc::from),
    Entrance::Local(_) => None,
};

let list = List::default()
    .page("/notes", show)                                    // people only
    .read("/notes/api", KeyNeeds::Right("read"), all)        // people, and keys with "read"
    .command("add-note", Verb::Post, "/notes/api", KeyNeeds::Right("write"), add);

let app = Router::new()
    .route("/about", get(about))                             // deliberately public
    .merge(ironstar_door::open_routes(&entrance))
    .merge(ironstar_door::principal_routes(&entrance))
    .merge(list.router(&entrance))
    .with_state(state)
    .layer(axum::middleware::from_fn_with_state(own_name, own_pages_only));
```

What the sketch does not show:

- **Migrations are one list.** `bring_up_to_date` takes the program's whole ordered list and skips as many scripts as the file has already run, so the door's scripts are appended to that list and never passed in a call of their own. The first of `TABLES` begins with `DROP TABLE IF EXISTS sessions`: a program that has a table of that name renames it in a script that stands before `TABLES`, or loses it without an error. Tables named `asked` or `keys_used` make the migration fail instead.
- **`layout`** is a `Look`: `Box<dyn Fn(&str, Raw<String>) -> Rendered<String> + Send + Sync>`, which is given a page's title and its content and returns the whole HTML document. The door renders its own pages through it. It has nothing to do with the `look` of [`ironstar-live`](../ironstar-live/README.md).
- **`Name`** is the prefix of the cookie names and of key texts: lower-case letters, digits and hyphens.
- **`RIGHTS`** are the permissions an API key can carry. An empty slice switches API keys off. The form also has a box "Everything that you may", which is `Scope::All` and contains rights that the program adds later. A right with `Tick::Set` is ticked in the form for a new key, and one with `Tick::Unset` is not; the box contains both. A right with `Tick::OwnOnly` is not ticked in the form, and the box never contains it: the box names what it leaves out, and a form that asks for both is refused with 400. A request by a key with `Scope::All` arrives with its `Scope` already written out as the rights it has, so `scope.has` in a handler agrees with the guard.
- **A route for everybody** is an ordinary axum route beside the list. Nothing marks it as intended; see [Detected and undetected mistakes](#detected-and-undetected-mistakes).
- **`own_pages_only` is the last layer**, so that it covers every route merged before it, the door's own included.
- **The door's paths are taken:** `/sign-in`, `/callback`, `/sign-out`, `/sign-out/server`, `/you`, `/people`, `/keys`, `/keys/end`. A program links to `/you`, the person's own page, and signs out with a form that posts to `/sign-out`; a page request without a session is redirected to `/sign-in` by the guard.
- **The kinds `Account`, `Rights`, `Session` and `Key`** are the door's streams. A program must not use these names for its own.

A handler takes `Principal`, or `Mine<T>` for a part of the state that implements `ForPrincipal`:

```rust
pub trait ForPrincipal { fn of(self, principal: &Principal) -> Self; }

impl ForPrincipal for Notes {
    fn of(self, principal: &Principal) -> Self {
        Self { repo: Arc::new(self.repo.of(principal.actor())), ..self }
    }
}
```

`principal.actor()` scopes an `EventRepository` to the principal's streams, which is stream ownership as [`../README.md`](../README.md) describes it.
A program that keeps data in tables of its own reads the person from the public field `Principal::person` (a `UserId`), and `Principal::key()` tells whether the request came by a key.
The re-check of a key inside the write transaction belongs to the event store and cannot be called on a transaction of the program's own.
A program gets it for its own tables by writing them on the transaction that `EventRepository::write` returns (`Unsaved::writing`) before `save`.
Otherwise the only re-check is `Principal::may_stay()`, outside any transaction.

### Settings

`SignIn::read` takes the prefix of the program's environment variables.

| Variable | Meaning |
|---|---|
| `{PREFIX}_ADDRESS` | the public origin, such as `https://ironstar.example.org`: `https`, or `http` on `localhost` or `127.0.0.1`, without path or query |
| `{PREFIX}_SIGN_IN_SERVER` | the issuer, under the same scheme rule |
| `{PREFIX}_SIGN_IN_CLIENT` | the client id |
| `{PREFIX}_SIGN_IN_SECRET_FILE` | a file with the client secret; white space around it, such as a final newline, is removed |
| `{PREFIX}_SIGN_IN_ADMIN` | the subject at that issuer whose owner always has both rights. Optional for the code; without it nobody ever gets a first right. A new person's subject is shown on the page that says he has no right yet. |

A partial set of the four required variables is an error at startup.
**With none of them the program runs without authentication**, as `Entrance::Local`: everybody who reaches the program is the same principal, `Principal::local()`, with the nil UUID and the right `Use`, the door's own routes are absent, and no person is written to the log.
This mode is meant for the machine the program runs on, and `Local::at` accepts it only on a loopback address.
Behind a reverse proxy it must never happen; the first row of [Threats](#threats) says what guards against it and what an operator does.

In local mode `List::router` accepts every right name, so a misspelled `KeyNeeds::Right` shows only once sign-in is on.
Streams written in local mode belong to nobody and stay visible to everybody after sign-in is switched on.

## Provider requirements

For whoever registers the program at an OpenID provider.

| Point | What the door does or needs |
|---|---|
| Redirect URI | `{ADDRESS}/callback` |
| Back-channel logout URI, optional | `{ADDRESS}/sign-out/server` |
| Discovery | `{issuer}/.well-known/openid-configuration`, read at the first sign-in and not at startup. Its `issuer` must equal the setting character for character, a final slash included. It must name `authorization_endpoint`, `token_endpoint` and `jwks_uri`, all `https` under an `https` issuer; `end_session_endpoint` is optional. |
| Flow | authorization code, `scope=openid`, with `state` and `nonce`. No access token is used and the userinfo endpoint is never called. |
| PKCE | method `S256` |
| Client authentication | the client secret in the form body of the token request (`client_secret_post`) |
| ID token signature | `EdDSA`, `ES256`, `ES384`, `RS256` or `PS256`, with a key of the JWKS. A token without `kid` is accepted only when the JWKS has exactly one key. |
| JWKS | Read when a token names a `kid` the door does not have, at most once in 60 seconds, or 5 seconds after a failed read, and kept in memory until the next such read. A key the provider withdraws stays trusted until then, or until a restart. |
| ID token claims | `iss` equal to the setting, `aud` exactly the one client id, `nonce`, `exp` in the future with no tolerance, a non-empty `sub`. `iat`, `azp` and `acr` are not read. |
| For a change of rights, a link or unlink of an account, and a new API key | The door sends `prompt=login` and `max_age=0`. The ID token must then carry `amr` with the value `mfa`, and an `auth_time` not earlier than the start of the request (to the second) and at most one minute ahead of the program's clock. The answer must arrive within 2 minutes. Otherwise the change fails with status 403. |
| Logout token | signature, `exp`, `iss`, an `aud` that contains the client id, the `events` member, no `nonce`, and `sub` or `sid` |
| The provider is down when the program starts | The program starts. Whoever has a session goes on working, because the guard never asks the provider. A sign-in answers 502 until the provider is back; discovery is tried again at each attempt. |

The door's HTTP client follows no redirects and gives up after 10 seconds.

## Authentication and authorization

```mermaid
flowchart TD
  %% names: own_pages_only, let_in, by_key, People::entry, StillOpen::still_holds
  A["own_pages_only<br/>Host is loopback or the configured host, or the path begins with /health;<br/>for an unsafe method, Origin and Sec-Fetch-Site are absent or name the same site;<br/>no answer may be shown in a frame"]
  A -->|otherwise| R403a["403"]
  A --> B{"let_in: is there an<br/>Authorization header?"}
  B -->|yes| K["by_key<br/>bearer has the form of a key of this program;<br/>the key's stream says made, not ended, not past its end;<br/>its person has Use now and never lost it since the key was made"]
  K -->|otherwise| R401k["401, WWW-Authenticate: Bearer"]
  K --> N{"the route's KeyNeeds"}
  N -->|"PeopleOnly, or a right<br/>the key's Scope lacks"| R403k["403"]
  B -->|no| C["People::entry<br/>hash of the cookie finds a session id;<br/>the session's stream says active and not past expires_at;<br/>the person's rights contain Use"]
  C -->|"no session"| R303["303 to /sign-in for a page, else 401"]
  C -->|"session, no Use"| R403c["403 page for a page, else 401"]
  N --> H["handler, with Principal in the request extensions"]
  C --> H
  H --> W["a write through a repository scoped by Principal::actor:<br/>StillOpen::still_holds reads the key again inside the write transaction.<br/>A session is not read again."]
```

Under `Entrance::Local` the second and third rows do not exist: every request that passes `own_pages_only` reaches the handler, and `own_pages_only` also refuses a request that carries a forwarding header (see [Threats](#threats)).

A request counts as asking for a page when it is a `GET`, accepts `text/html`, and carries no `datastar-request` header.
A request that shows an `Authorization` header is never looked up by its cookie.
An answer that passed the guard, and every page of the door, gets `Cache-Control: no-store` unless the handler set that header.
A principal that came by a key has only `Right::Use`, whatever its person holds, and is refused on every `PeopleOnly` route, which includes all pages of the door.
Whether a key may pass a route, make a key or end one is decided by `may` of `ironstar-session`, which the door calls in `by_key`, `make_key` and `end_key`.
`/sign-in`, `/callback`, `/sign-out`, `/sign-out/server` and `/you` are not behind the guard.

**Sessions.**
The session cookie holds 256 random bits, made after the callback succeeded; the table `sessions` holds its SHA-256.
It is `HttpOnly`, `SameSite=Lax`, `Path=/`, and under an `https` address `Secure` and named `__Host-{name}-session`.
The cookie `asked`, which binds a pending authorization request to the browser, has the same attributes and lasts ten minutes.
A session lasts 12 hours from sign-in and is never extended.
It ends earlier through sign-out, a back-channel logout, unlinking the account it was begun with, or `People::end_all`.
The event that begins a session and its row in `sessions` are written in one transaction, which also reads again whether the account still belongs to the person; so each of those three ways of ending finds every session that has begun, and no session begins by an account that was unlinked meanwhile.
Whether a person keeps another account is read in the transaction that unlinks one, so two requests at the same moment cannot take off the last two.
`tests/races.rs` tries each of these on a database file.

**Rights.**
`Right::Use` lets a person in, and `Right::GiveRights` lets a person grant and revoke both on `/people`.
They are read from the log at every request.
The door has no others: a person with `Use` passes the guard of every route of the `List`, and what he may read and change beyond that is stream ownership and the program's own rules.
Whether a person holds `GiveRights` is read again in the transaction that stores the change, without the events of this very change; so two who take it from each other at the same moment cannot both lose it, and nobody gives himself back what was taken from him.
This relies on the database letting one writer wait for the other.

**API keys.**
A key's text is `{name}_key_` and 64 hexadecimal digits; it is shown once and only its SHA-256 is stored, as the id of a stream of kind `Key`.
Its scope, its end (the form proposes 90 days) and its name cannot be changed.
The keys of a person who loses `Use` end, and do not work again when the right is given back; the keys of the administrator named in the settings are exempt from that.
`Principal::has_key_for` tells a program whether a key of this person that lets in now has a certain right, so that a page can say when none has.
`KeyNeeds::AskedByTheRules` lets every valid key pass the guard and leaves the decision to the handler.
A key can be marked `alone`, which the form explains as "one agent uses it, one run at a time"; the door passes the mark to the handler in `Principal::key()` and attaches no rule to it.
The program `ironstar` passes no rights, so it has no API keys: every bearer is answered 401 and `/keys` is absent.

**Why a session is not read again at the write.**
For a key, `Principal::actor()` attaches the re-check that `EventRepository::decide` runs after `BEGIN IMMEDIATE`; a key that no longer lets in ends the command with `GiveError::NoMore`, and with one writer at a time no revocation can fall between that read and the commit.
For a session it attaches nothing, on purpose: what a signed-in person typed is not lost because the session ran out in that moment.
The guard runs before the request body is read, so this window has no bound of the door's own; the program's timeouts bound it.

## Threats

The tests named here are in `ironstar/tests/all/sign_in.rs` unless a crate is given.
All pass, and none was seen to fail on a planted fault, so in the vocabulary of [`../README.md`](../README.md#conformance-to-the-specification) every line is Open.
The theorems about these rules are about the Lean definitions; see [`ironstar-session`](../ironstar-session/README.md).

| Threat | What the code does | Where it ends | Test |
|---|---|---|---|
| **The sign-in settings are missing on a public deployment** | In local mode `own_pages_only` accepts only a loopback `Host`, and refuses with 403 every request that carries `Forwarded`, `X-Forwarded-For` or `X-Forwarded-Host`, paths under `/health` excepted; the log then says that the program runs without sign-in. | A proxy that sends none of these headers and does not pass `Host` on is not noticed, and everybody who reaches it is then the one local principal. Configure the proxy to pass `Host` on, which sign-in needs anyway, and to send one of the three headers. After each deployment request a page through the public name without a cookie: the answer must be a redirect to `/sign-in`. Nothing in the door lets a program demand sign-in: the program decides what it does when `SignIn::read` returns `None`, and `ironstar` then starts only with the word `--local`. | `pages_of_other_sites_are_refused` in this crate, for the three headers |
| Session fixation | No session exists before authentication, and a session the browser already had is ended at sign-in. Under `https` the `__Host-` prefix keeps another host of the same domain from setting the cookie. | Under `http` on localhost there is no prefix, and browsers send cookies to every port of a host. Use `http` for development only. | none for the ending of the earlier session |
| Login CSRF, a forged or replayed callback | The callback is accepted only when the `asked` cookie equals `state`, before the code is redeemed; the row for that `state` is deleted by the statement that reads it, and the cookie is cleared in every outcome. | A callback with the wrong cookie also uses the request up. Nobody is let in by that; the sign-in is started again. | `an_answer_is_good_once_and_in_one_browser` |
| Replay of an authorization code or an ID token | `state` is single-use, the ID token must carry the nonce stored with it, and the code is redeemed with the PKCE verifier and the client secret. | Whether a code can be redeemed twice is the provider's matter. | `no_lie_lets_anybody_in` |
| A forged ID token, or one for another client | The signature is checked before any claim is used, for logout tokens too, and only the five asymmetric algorithms are accepted. | A key the provider withdraws stays trusted as the provider table says: restart the program after a provider's key was compromised. Since the JWKS is read at most once in 60 seconds, a rotation can be noticed that much late. While the provider does not answer, forged tokens can keep one request to it open at a time, for up to 20 seconds, and a sign-in that needs a new key waits for that request. | `no_lie_lets_anybody_in` |
| CSRF on a request that changes something | `own_pages_only` refuses every unsafe method whose `Origin` names another host or port than `Host`, or whose `Sec-Fetch-Site` is not `same-origin`. The session cookie is `SameSite=Lax`. | The scheme of `Origin` is not compared, and a request with neither header passes. A handler that changes something on `GET` is not covered: keep changes to `List::command`. | `pages_of_other_sites_are_refused` in this crate |
| A page that shows the program in a frame and leads a click onto one of its buttons, also from another host of the same domain | Every answer that passes `own_pages_only`, a refusal too, has `Content-Security-Policy: frame-ancestors 'none'`. | A program that wants to be shown in a frame cannot use `own_pages_only` as it is. | `no_answer_may_be_shown_in_a_frame` in `ironstar` |
| DNS rebinding | `own_pages_only` refuses every request whose `Host` is neither loopback nor the configured host. | Every path whose text begins with `/health` is exempt. | the same |
| Open redirect after sign-in | `own_page` reduces the return path to `/` unless it is a path of this origin. | | `an_answer_is_good_once_and_in_one_browser` |
| A stolen session cookie | It cannot change a right, link or unlink an account, or make a key without a new login at the provider. | It is good for everything else until the session ends, at most 12 hours after sign-in, plus a write that was already past the guard. A session is not bound to an address or a browser, and a person has no page that lists or ends his other sessions. | `a_key_is_made_only_after_he_has_proved_that_it_is_he` |
| An open session left unattended | The same new login; the change is bound to the person and to its content, and a linked account is accepted only while the browser is still signed in as the person who proved. | The check rests on what the provider states. The request for a new login passes through the browser, so what counts in the end is `auth_time`: a login of the same person anywhere at the provider within the two minutes satisfies it (comment on `Token::check`). The code takes `mfa` to mean that a second factor was used, and some providers send it whenever the account has one (comment on `Token::how`). The second round of linking asks for a login with the new account and not for `mfa`. Choose a provider that reports `amr` for the login at hand. | `a_minute_at_an_open_session_does_not_make_him_somebody_else_for_ever`, `another_account_is_linked_only_on_purpose` |
| A key revoked, expired, or orphaned during a command | Read again inside the write transaction. | Writes through a scoped `EventRepository` only: `give`, `write` and `decide`. | `what_was_under_way_is_not_written_after_the_end`, `whoever_loses_his_access_loses_his_keys_for_good` |
| An open page after sign-out or loss of `Use` | `Principal::still` drops what was read once the principal is gone. | When the connection closes is in [`ironstar-live`](../ironstar-live/README.md). | `an_open_page_gets_nothing_more_after_he_has_signed_out`, `an_open_page_shows_only_what_is_his_and_only_while_he_may` |
| A restored backup reopens ended sessions and keys | `People::end_all` ends every session and key; `ironstar` runs it as `ironstar end-sessions`. | Somebody has to run it. Rights and account links that were taken since the backup come back and nothing reverts them. | `after_an_older_copy_everybody_signs_in_again`, `a_key_ends_at_its_time_and_after_an_older_copy` |
| A reader of the database file or of a backup | Session tokens and key texts are stored only as SHA-256. | In the clear: the provider's session id of each session, and `state`, nonce and PKCE verifier of each pending request, until the browser returns or, if it never does, until the first sign-in after ten minutes; permanently, issuer and subject of each account, the id of each person and the name of each key. | `the_text_of_a_browser_is_not_in_the_database` in `ironstar-session-store` |

Not handled:

- **No rate limit.** `POST /sign-in` needs no authentication and writes one row each time. Nothing counts failed callbacks or wrong bearer tokens. A bearer that does not have the form of a key is refused before the log is read.
- **The database file is the authority.** Events are not signed, so whoever can write the file can change rights; its permissions and those of its backups are the protection.
- **Script injection.** `own_pages_only` lets no page show the program in a frame, but no `Content-Security-Policy` limits which scripts run; a program that needs that adds it as a layer. `HttpOnly` means that a script cannot read the cookie; it can still act with the session.
- **Local mode on a shared machine:** every user and process of the machine is the same principal.
- **A logout message that arrives before its sign-in is finished here ends nothing.** A back-channel logout ends the sessions that exist when it arrives; one for a sign-in whose callback is still under way finds none, and the session then begins.
- **No idle timeout and no rotation of the session token.**
- **A logout token is accepted again until its `exp`.** Its `jti`, its `iat` and the `typ` of its header are not read. Accepting one again can only end sessions.
- **The `Host` header must reach the program, unchanged,** or every request outside `/health` gets 403. The `Secure` attribute follows the configured address, not the connection.
- **The administrator named in the settings** is whoever can set the environment, and cannot be changed without a restart.
- **A provider that renames its subjects.** `People::renamed` moves a person to a new account; no page or command of `ironstar` calls it.

## Detected and undetected mistakes

| Mistake | Caught by |
|---|---|
| local mode on an address that is not loopback | the type: `Local::at` is the only constructor of `Local`. It does not see a proxy. |
| a `Name` that browsers would not keep as a cookie name | an assertion in the `const fn Name::new`: a compile error in a `const`, a panic otherwise |
| two commands with one name; with sign-in on, a route that needs a right the door does not give out | a panic in `List::router`, at startup |
| sign-in settings that are incomplete, or an address that is not `https` | an error from `SignIn::read`, at startup |
| a handler that takes `Principal` on a route outside the `List` | at the first request: 401 |
| a program that did not put `TABLES` into its migrations | at the first sign-in: a database error |
| a command added to `ironstar` without its line in `tests/all/commands.txt` | the test `every_command_stands_here_with_its_right` in `ironstar` |
| a stored `Account`, `Rights` or `Session` event of an earlier version that this one cannot read | `a_kept_log_says_who_may_do_what` in `tests/kept_log.rs`; it holds no `Key` event |

Nothing guards these:

- a right that should take its own tick and is declared with `Tick::Unset`: every key with `Scope::All` has it from the next start on;
- a route beside the `List` whose handler does not take `Principal`: it answers everybody, and nothing tells an intended public route from a forgotten one;
- a program that does not wrap its router in `own_pages_only`, or merges a route after that layer: the door's own forms then have no CSRF check beyond `SameSite=Lax`;
- a handler that takes the unscoped repository from the program's state and not `Mine<T>`: it acts for no person, so it does not find the streams of people, and what it creates belongs to nobody and is shared by all; a key is not checked again;
- a route with `KeyNeeds::AskedByTheRules` whose handler never reads `Principal::key()`: every valid key may use it;
- a handler in `List::page` or `List::read` that changes something: `GET` is exempt from the `Origin` check;
- a route of the program whose path begins with `/health`, such as `/health-records`: it is outside the DNS-rebinding check;
- a `Door` built by hand, as the tests do, with an `http` address: the `https` rule is in `SignIn::read` only;
- a read passed to `Principal::still` that has an effect: it runs before the check;
- a misspelled right in `KeyNeeds::Right` while the program runs in local mode.
