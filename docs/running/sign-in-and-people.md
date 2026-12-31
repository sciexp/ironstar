# Sign-in and people

People log in at an OpenID Connect provider that you have already, and ironstar decides what each of them may do.
When somebody cannot get in, begin with [the table of what the person sees](#users-and-permissions).

## Identity provider

ironstar is a client of one OpenID Connect provider.
Register there:

| Point | Value |
|---|---|
| Redirect URI | `https://ironstar.example.org/callback` |
| Back-channel logout URI, if the provider has it | `https://ironstar.example.org/sign-out/server` |
| Flow | authorization code with PKCE, method `S256` |
| Client authentication | the secret in the body of the token request (`client_secret_post`) |
| Scope | `openid` only. ironstar knows an account by issuer and `sub` and reads no name or e-mail address. |
| ID token | signed with `EdDSA`, `ES256`, `ES384`, `RS256` or `PS256` |
| Issuer | `IRONSTAR_SIGN_IN_SERVER` must be exactly the `issuer` of the provider's discovery document |

The discovery document is fetched at the first sign-in, not at start: ironstar starts while the provider is down, and sign-in fails until it is back.
For a provider with a certificate of your own authority, `SSL_CERT_FILE` names the file of authorities; this was not tried. Without it the log says "the sign-in server cannot be asked".

**The requirement that many providers do not meet by default.**
Before every change of rights and every linking of accounts, ironstar sends the person who asks for it to the provider to sign in anew, with `prompt=login` and `max_age=0`.
It carries the change out only if the ID token that comes back has `mfa` among the values of `amr` and an `auth_time` that is not earlier than this request and at most one minute ahead of ironstar's clock.
So configure the provider to issue `amr` with `mfa` for a sign-in with a second factor or a passkey, give the administrators such a factor, and keep the clocks right: a provider whose clock is behind ironstar's by more than the seconds a sign-in takes fails every change.
ironstar does not show the token it received; look at one with the provider's own tools.
Each change needs its own new sign-in.

## Users and permissions

**The first administrator** is the account whose `sub` stands in `IRONSTAR_SIGN_IN_ADMIN`.
It may use ironstar and give and take rights, and nobody can take that away in the browser.
The setting is read at every start, so it can be set or changed later with a restart.
If you do not know the `sub`, start without the setting and sign in: the page that refuses you shows it.

**Everybody else:**

1. The person signs in once and gets a page, with status 403, that shows a number.
2. The person sends you the number. `/people` lists numbers and no names, so keep your own list.
3. You open `/people`, press "Give" under "Use ironstar" for that number, and sign in anew at the provider.

Try step 3 with a second account before you invite anyone; it is where a provider without `amr` fails.

**When somebody cannot get in:**

| What the person sees | Cause | What to do |
|---|---|---|
| A page "You are signed in" with a number | no right yet | give it on `/people` |
| You, after pressing "Give" or "Take": "This needs a new sign-in" | the token lacks `mfa` in `amr`, or `auth_time`; the provider's clock is behind ironstar's, or more than a minute ahead; or you signed in there with an account that is not yours here | the provider's configuration, the clocks |
| "Signing in took too long." | more than two minutes at the provider for such a change, ten for an ordinary sign-in | again |
| 403 on pressing a button, pages open | the proxy does not send the `Host` of `IRONSTAR_ADDRESS` | the proxy block |
| 403 on every page | ironstar was started with `--local` | the unit; the log of the start |
| "The sign-in server does not answer as it should" | the provider is down, or the issuer differs from the setting | the provider; `IRONSTAR_SIGN_IN_SERVER` |
| A further tab stays empty | the proxy speaks HTTP/1.1 to the browser | HTTP/2 |

**When somebody leaves:**

1. Disable the account at the provider. That alone does not end a session here: a session lasts 12 hours from sign-in, unless the provider sends a back-channel logout.
2. If the person is the administrator of the settings, change `IRONSTAR_SIGN_IN_ADMIN` and restart; until then `/people` has no button for that person.
3. Press "Take" under "Use ironstar" on `/people`. It holds from the person's next request.

The person's to-do entries and runs stay in the database and cannot be erased; nobody else sees them in ironstar.
Tables that the person's runs computed stay in the folder of tables.

**Accounts and persons.**
Rights and entries belong to a person, and a person can have several accounts.
On `/you`, "Add another account" links a further account: first a new sign-in with an account the person has, then the sign-in with the new one.
When an account is going to be made anew at the provider, which gives it a new `sub`, link the new account while the old one still works.
Afterwards the new account is a new person without rights and without the old entries, and nothing in ironstar moves them.
Entries made while ironstar ran without sign-in are shown to nobody who signs in.

ironstar gives out no API keys.
A script reaches it only without sign-in, from the same machine, or with a browser's session cookie.
