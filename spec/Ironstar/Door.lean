import Ironstar.People

/-!
# At the door

What passes between ironstar and the sign-in server when somebody signs in, by OpenID
Connect with a code. The server is known by its address only, whatever program it is. That
its signature is right is checked before anything here is asked.
-/
namespace Ironstar

/-- What for he is sent to the sign-in server. -/
inductive Purpose where
  | enter
  /-- Another account for somebody who is signed in. -/
  | link (person : UserId)
  /-- He is signed in already and shall prove anew that it is he, for one command. -/
  | prove (person : UserId) (command : CommandId)
  deriving DecidableEq, Repr

def Purpose.isProof : Purpose → Bool
  | .prove .. => true
  | _ => false

/-- What ironstar keeps while somebody is at the sign-in server. The three texts are made at
random for this one time. The browser holds the same `state`, so an answer that was begun
in another browser is not taken. -/
structure Asked where
  state : String
  nonce : String
  verifier : String
  began : Time
  /-- Where he wanted to go. -/
  back : String
  purpose : Purpose
  deriving DecidableEq, Repr

/-- How long somebody may take at the sign-in server. -/
def Asked.lasts : Nat := 10 * 60 * 1000
/-- For a proof it is short: somebody else could wait until the real person signs in. -/
def Asked.proofLasts : Nat := 2 * 60 * 1000

/-- What the server says of him, after its signature was checked. -/
structure Token where
  issuer : String
  /-- Whom it was made for. -/
  audience : List String
  subject : String
  nonce : Option String
  expires : Time
  /-- When he last signed in at the server, anywhere. -/
  signedInAt : Option Time
  /-- How. The word "mfa" stands for a passkey. At some servers it says only that the account
  has one, not that he was asked for it this time. -/
  how : List String
  /-- The server's own session. -/
  session : Option String
  deriving DecidableEq, Repr

/-- The server that is trusted, and ironstar's name there. Both are settings. -/
structure Trusted where
  issuer : String
  client : String
  deriving DecidableEq, Repr

inductive NotTaken where
  /-- Nobody has asked, he has asked in another browser, or the answer came twice. -/
  | notAsked
  | tooLate
  | otherIssuer
  /-- It was made for another program, or for others besides. -/
  | notForUs
  | otherNonce
  | over
  /-- For a proof: he last signed in before he was asked, or the account has no passkey. -/
  | noProof
  deriving DecidableEq, Repr

/-- How far the server's clock may be ahead of ours. -/
def Token.ahead : Nat := 60 * 1000

/-- For a proof the server is told to ask him again, whatever session it has, and only an
account with a passkey is taken. One gap remains: whoever sits at an open session of somebody
else, and takes that wish out of the address on the way to the server, passes if the real
person signs in anywhere in the two minutes that a proof may take. -/
def Token.check (trusted : Trusted) (asked : Asked) (token : Token) (now : Time) : Except NotTaken Account :=
  if token.issuer ≠ trusted.issuer then .error .otherIssuer
  else if token.audience ≠ [trusted.client] then .error .notForUs
  else if token.nonce ≠ some asked.nonce then .error .otherNonce
  else if token.expires.millis ≤ now.millis then .error .over
  else if asked.purpose.isProof ∧ ¬ (token.how.contains "mfa" ∧ token.signedInAt.any fun at_ => asked.began.millis ≤ at_.millis ∧ at_.millis ≤ now.millis + Token.ahead) then
    .error .noProof
  else .ok ⟨token.issuer, token.subject⟩

/-- For which command it was proved. The account must belong to the person who was asked:
another one who signs in proves nothing for him. -/
def Purpose.proved (purpose : Purpose) (owner : Option UserId) : Option CommandId :=
  match purpose with
  | .prove person command => if owner = some person then some command else none
  | _ => none

/-- Whom the account shall belong to, if he has asked for another one. He is asked for only
after a proof by an account that he has already, and must still be signed in when he comes back.
Otherwise a minute at somebody's open session would be enough to be that person for ever. -/
def Purpose.linkTo (purpose : Purpose) (signedIn : Option UserId) : Except NotTaken (Option UserId) :=
  match purpose with
  | .link person => if signedIn = some person then .ok (some person) else .error .notAsked
  | _ => .ok none

/-- The browser comes back with `state`. What was kept is used up by it, whatever comes of
it, so the same answer is not taken twice. -/
def takeBack (kept : List Asked) (browser state : String) (now : Time) : List Asked × Except NotTaken Asked :=
  match kept.find? (·.state = state) with
  | none => (kept, .error .notAsked)
  | some asked =>
    let rest := kept.filter (·.state ≠ state)
    let lasts := match asked.purpose with | .enter => Asked.lasts | _ => Asked.proofLasts
    if browser ≠ state then (rest, .error .notAsked)
    else if asked.began.millis + lasts ≤ now.millis then (rest, .error .tooLate)
    else (rest, .ok asked)

/-- Where he is sent afterwards: to a page of ironstar, never to another site. Browsers read
"//name" and "/\name" as the address of another one. -/
def ownPage (path : String) : String :=
  match path.toList with
  | '/' :: next :: _ => if next = '/' ∨ next = '\\' ∨ path.toList.any (·.toNat < 32) then "/" else path
  | _ => "/"

/-! ## Signing out at the server -/

/-- The server says that somebody has signed out there. It names the person, or one of its
own sessions, or both. One session is the ordinary case. -/
structure SignedOut where
  issuer : String
  audience : List String
  subject : Option String
  session : Option String
  /-- Never there. A token for signing in has one, and must not pass for this one. -/
  nonce : Option String
  /-- It carries the word for this kind of message. -/
  saysSo : Bool
  deriving DecidableEq, Repr

/-- Whether a session of ours ends. `there` is the server's session that ours came from. It is
what the token named when he signed in (`Token.session`), kept beside our session and not in
the log, which is never erased: at some servers it is what opens that session. A session whose
token named none is ended by a message that names the person, whatever session it names. A message that names neither
is no message. -/
def SignedOut.ends (out : SignedOut) (trusted : Trusted) (session : Session) (there : Option String) : Bool :=
  out.saysSo && out.issuer = trusted.issuer && out.audience.contains trusted.client && out.nonce.isNone &&
  (out.subject.isSome || out.session.isSome) &&
  match session with
  | .active _ account _ =>
    account.issuer = out.issuer && out.subject.all (· = account.subject) && out.session.all (fun s => there = some s ∨ there = none ∧ out.subject.isSome)
  | _ => false

end Ironstar
