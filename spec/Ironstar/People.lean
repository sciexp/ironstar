import Ironstar.Session

/-!
# People, and what they may do

ironstar knows a person by a number of its own. He signs in by an account at a sign-in
server, and can have several, each linked by himself. A new person may do nothing until
somebody gives him a right.
-/
namespace Ironstar

/-! ## Whose an account is

One stream for each account. So two sign-ins at the same moment cannot make two people of
one: the second finds what the first has written. -/

inductive LinkCommand where
  /-- The sign-in server has said that this person came by this account. -/
  | link (person : UserId)
  /-- He gives it up. -/
  | unlink (person : UserId)
  deriving DecidableEq, Repr

inductive LinkEvent where
  | linked (person : UserId)
  | unlinked
  deriving DecidableEq, Repr

inductive LinkRefusal where
  /-- It is somebody's, and is taken from nobody. -/
  | someoneElses
  deriving DecidableEq, Repr

instance : IsFinal LinkEvent := ⟨fun _ => false⟩

def evolveLink : Option UserId → LinkEvent → Option UserId
  | _, .linked person => some person
  | _, .unlinked => none

def decideLink : LinkCommand → Option UserId → Except LinkRefusal (List LinkEvent)
  | .link person, none => .ok [.linked person]
  | .link person, some owner => if person = owner then .ok [] else .error .someoneElses
  | .unlink person, owner => if owner = some person then .ok [.unlinked] else .error .someoneElses

/-- Whom an account belongs to. The program gives both commands, after the sign-in server has
said who he is. That he keeps one account to come in by is not known here: the others stand in
other streams. -/
def links : Area LinkCommand (Option UserId) LinkEvent LinkRefusal where
  kind := "account"
  decider := ⟨decideLink, evolveLink, none⟩
  giver _ := .program

/-- The address of a server has no blank in it, so two accounts never share a stream. -/
def Account.stream (account : Account) : String := account.issuer ++ " " ++ account.subject

/-- Who has signed in. An account that belongs to nobody makes a new person, with a number
that was never used. Somebody who is signed in can ask to have another account linked to
him; only then does it become his. That he is still signed in on a shared computer when
another one comes links nothing, and neither does an equal e-mail address. -/
def whoCame (owner : Option UserId) (linkTo : Option UserId) (fresh : UserId) : Except LinkRefusal UserId :=
  match owner, linkTo with
  | some owner, some person => if owner = person then .ok person else .error .someoneElses
  | some owner, none => .ok owner
  | none, some person => .ok person
  | none, none => .ok fresh

/-! ## Rights -/

inductive Right where
  /-- To use ironstar: everything that is one's own, and what others have made public. -/
  | use
  /-- To give rights to others and take them back. -/
  | giveRights
  deriving DecidableEq, Repr

def mayGiveRights (rights : List Right) : Bool := rights.contains .giveRights

/-- Somebody who may change rights. Without the right to it nobody can be one, so no command
can be written that comes from anybody else. What he holds was read just before: it stands in
another stream, so a right that is taken from him at that moment may still serve him once. -/
structure Giver where
  person : UserId
  rights : List Right
  may : mayGiveRights rights = true
  deriving DecidableEq, Repr

def Giver.of (person : UserId) (rights : List Right) : Option Giver :=
  if may : mayGiveRights rights = true then some ⟨person, rights, may⟩ else none

/-- `person` is whose rights change. -/
inductive RightCommand where
  | give (person : UserId) (right : Right) (giver : Giver)
  | take (person : UserId) (right : Right) (giver : Giver)
  deriving DecidableEq, Repr

/-- The log keeps who has changed it. -/
inductive RightEvent where
  | given (right : Right) (giver : UserId)
  | taken (right : Right) (giver : UserId)
  deriving DecidableEq, Repr

instance : IsFinal RightEvent := ⟨fun _ => false⟩

def evolveRights (rights : List Right) : RightEvent → List Right
  | .given right _ => if right ∈ rights then rights else rights ++ [right]
  | .taken right _ => rights.filter (· ≠ right)

inductive RightRefusal where
  /-- Nobody takes from himself the right to give rights, so somebody always has it. -/
  | yourself
  deriving DecidableEq, Repr

/-- One stream for each person, with the rights he was given. -/
def rights : Area RightCommand (List Right) RightEvent RightRefusal where
  kind := "rights"
  decider.decide command held := match command with
    | .give _ right giver => .ok (if right ∈ held then [] else [.given right giver.person])
    | .take person right giver =>
      if right = .giveRights ∧ giver.person = person then .error .yourself
      else .ok (if right ∈ held then [.taken right giver.person] else [])
  decider.evolve := evolveRights
  decider.initial := []
  giver _ := .person

/-- What a person may do. The settings name one account whose owner has every right. That
is written nowhere in the log, so nobody can take it, and there is always one who can give
rights. Nobody gets a right for coming first. -/
def held (named : Account) (accounts : List Account) (written : List Right) : List Right :=
  if named ∈ accounts then [.use, .giveRights] else written

/-! ## Entry -/

inductive Entry where
  /-- Nobody is signed in: he sees the page for signing in, and nothing else. -/
  | signIn
  /-- Known, and without the right to use ironstar. He sees that, and can sign out. -/
  | noRight (person : UserId)
  | in_ (person : UserId) (rights : List Right)
  deriving DecidableEq, Repr

/-- Asked before every request, and not only once at the beginning: a right that was taken
is gone with the next request. -/
def entry (session : Session) (now : Time) (rightsOf : UserId → List Right) : Entry :=
  match session.userAt now with
  | none => .signIn
  | some person => if .use ∈ rightsOf person then .in_ person (rightsOf person) else .noRight person

/-! ## Mine and public

This is about what people make: entries of the to-do list, workspaces with what is in them,
and queries. Accounts and sessions are begun by the program, and rights by somebody else than
their holder; they have their own rules, above. -/

variable {Event : Type}

/-- Who gave the first command on a stream. What the program began belongs to nobody. -/
def Log.begunBy (log : Log Event) (stream : StreamId) : Option UserId :=
  match (log.ofStream stream).head?.map (·.command) with
  | some (CommandId.given person _) => some person
  | _ => none

/-- What somebody has made is his, from the first event on. Another one gets the same
answer as for something that does not exist, so he does not learn that it does. -/
def Log.isHis (log : Log Event) (person : UserId) (stream : StreamId) : Bool :=
  log.begunBy stream = some person

/-- A command on a stream: on one that exists only by its owner; a new one by anybody. -/
def Log.mayWrite (log : Log Event) (person : UserId) (stream : StreamId) : Bool :=
  (log.ofStream stream).isEmpty || log.isHis person stream

/-- What a list page of one person is made of. -/
def Log.of (log : Log Event) (person : UserId) : List (Recorded Event) :=
  log.events.filter fun r => log.isHis person r.stream

end Ironstar
