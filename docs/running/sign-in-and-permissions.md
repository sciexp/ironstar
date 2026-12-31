# Sign-in and permissions

Users sign in at an OpenID Connect provider that you already operate or use, and ironstar controls what each of them may do.
Every user with permission to use ironstar sees every dataset; to-do entries and runs are visible only to the user who created them.
When a user has no access, begin with [the table of symptoms](#users-and-permissions).

## Identity provider

ironstar is a client of one OpenID Connect provider.
Register there:

| Setting | Value |
|---|---|
| Redirect URI | `https://ironstar.example.org/callback` |
| Back-channel logout URI, if the provider supports it | `https://ironstar.example.org/sign-out/server` |
| Flow | authorization code with PKCE, method `S256` |
| Client authentication | the client secret in the body of the token request (`client_secret_post`) |
| Scope | `openid` only. ironstar identifies an account by issuer and `sub` and reads no name or e-mail address. |
| ID token | signed with `EdDSA`, `ES256`, `ES384`, `RS256` or `PS256` |
| Issuer | `IRONSTAR_SIGN_IN_SERVER` must exactly match the `issuer` in the provider's discovery document |

The discovery document is fetched at the first sign-in, not at start: ironstar starts while the provider is unavailable, and sign-in fails until it is available again.
If the provider's certificate is issued by your own certificate authority, set `SSL_CERT_FILE` to the file with the CA certificates; this was not tested. Without it the application log says "the sign-in server cannot be asked".

**The requirement that many providers do not meet by default.**
Before every change of permissions and every linking or unlinking of accounts, ironstar redirects the user who requests it to the provider for re-authentication, with `prompt=login` and `max_age=0`.
It makes the change only if the returned ID token has `mfa` among the values of `amr` and an `auth_time` that is not earlier than this request and at most one minute ahead of ironstar's clock.
So configure the provider to issue `amr` with `mfa` for a sign-in with a second factor or a passkey, give the administrators such a factor, and keep the clocks synchronized: if the provider's clock is behind ironstar's by more than the few seconds between the request and the re-authentication, every such change fails.
ironstar does not show the token it received; inspect one with the provider's own tools.
Each change needs its own re-authentication.

## Users and permissions

An *account* is an account at the provider, identified by issuer and `sub`.
A *user* is the identity in ironstar to which one or more accounts are linked, identified by a UUID, the user ID.
The pages of ironstar call a permission a "right" and the user ID a "number".

**The first administrator** is the account whose `sub` is set in `IRONSTAR_SIGN_IN_ADMIN`.
It can use ironstar and grant and revoke permissions, and nobody can revoke its permissions in the browser.
The setting is read at every start, so it can be set or changed later with a restart.
If you do not know the `sub`, start without the setting and sign in: the page that denies you access shows it.

**Every other user:**

1. The user signs in once and gets a page, with status 403, that shows the user ID.
2. The user sends you the user ID. `/people` lists user IDs and no names, so keep your own list of who has which ID.
3. You open `/people`, press "Give" under "Use ironstar" for that user ID, and authenticate again at the provider.

Test step 3 with a second account before you invite anyone; a provider without `amr` fails there.

**When a user has no access:**

| Symptom | Cause | What to check or do |
|---|---|---|
| A page "You are signed in" with the user ID | no permission granted yet | grant it on `/people` |
| For an administrator, after pressing "Give" or "Take": "This needs a new sign-in" | the token lacks `mfa` in `amr`, or `auth_time`; the provider's clock is behind ironstar's, or more than a minute ahead; or the administrator signed in at the provider with an account that is not linked to the same user in ironstar | the provider's configuration, the clocks |
| "Signing in took too long." | more than two minutes at the provider for such a change, ten for an ordinary sign-in | sign in again |
| 403 after pressing a button, although pages open | the reverse proxy does not send the `Host` of `IRONSTAR_ADDRESS` | the configuration of the reverse proxy |
| 403 on every page | ironstar was started with `--local` | the systemd unit; the application log of the start |
| "The sign-in server does not answer as it should" | the provider is unavailable, or the issuer differs from the setting | the provider; `IRONSTAR_SIGN_IN_SERVER` |
| An additional tab stays empty | the reverse proxy uses HTTP/1.1 to the browser | enable HTTP/2 |

**When a user leaves:**

1. Disable the account at the provider. That alone does not end a session in ironstar: a session lasts 12 hours from sign-in, unless the provider sends a back-channel logout.
2. If the user is the administrator named in the settings, change `IRONSTAR_SIGN_IN_ADMIN` and restart; until then `/people` has no button for that user.
3. Press "Take" under "Use ironstar" on `/people`. It takes effect with the user's next request.

The user's to-do entries and runs stay in the database and cannot be erased; no other user sees them in ironstar.
Tables computed by the user's runs stay in the directory of tables.

**Accounts and users.**
Permissions and entries belong to a user, and a user can have several accounts.
On `/you`, "Add another account" links an additional account: first the user re-authenticates with an account that is already linked, and then signs in with the new one.
When an account is going to be recreated at the provider, which gives it a new `sub`, link the new account while the old one still works.
If it was not linked before the old account stopped working, the new account is a new user without permissions and without the old entries, and no page or command of ironstar transfers them.
Entries created while ironstar ran without sign-in are not shown to any signed-in user.

ironstar issues no API keys.
A script can access it only without sign-in, from the same machine, or with a browser's session cookie.
