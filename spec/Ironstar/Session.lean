import Ironstar.Area

/-!
# Sign-in

A session begins when a sign-in server has said who somebody is, and it ends when he signs
out, here or there, or when its time is over.
-/
namespace Ironstar

/-- An account at a sign-in server: who somebody is there. The issuer is the server's own
address, and the subject its name for the person, which it never gives to another. His
e-mail address is neither: it can change hands. -/
structure Account where
  issuer : String
  subject : String
  deriving DecidableEq, Repr

inductive SessionCommand where
  | create (user : UserId) (account : Account) (expires : Time)
  /-- More time, asked for at a time. -/
  | refresh (now expires : Time)
  /-- Signing out. -/
  | invalidate
  /-- The person has signed out at the sign-in server. -/
  | endedThere
  /-- Says that the time is over. -/
  | expire (now : Time)
  deriving DecidableEq, Repr

/-- The log is never erased. So nothing is said in it of a person's name, address or browser. -/
inductive SessionEvent where
  | created (user : UserId) (account : Account) (expires : Time)
  | refreshed (expires : Time)
  | invalidated
  | expired
  deriving DecidableEq, Repr

inductive SessionRefusal where
  | alreadyActive
  | noActiveSession
  | expired
  | invalidated
  /-- Its time is not over. -/
  | stillValid
  deriving DecidableEq, Repr

inductive Session where
  | none
  | active (user : UserId) (account : Account) (expires : Time)
  | expired
  | invalidated
  deriving DecidableEq, Repr

instance : IsFinal SessionEvent where
  isFinal
    | .expired | .invalidated => true
    | _ => false

/-- An event that does not fit changes nothing. -/
def Session.evolve : Session → SessionEvent → Session
  | .none, .created user account expires => .active user account expires
  | .active user account _, .refreshed expires => .active user account expires
  | .active .., .invalidated => .invalidated
  | .active .., .expired => .expired
  | session, _ => session

def Session.decide : SessionCommand → Session → Except SessionRefusal (List SessionEvent)
  | .create user account expires, .none => .ok [.created user account expires]
  | .create .., .active .. => .error .alreadyActive
  | .refresh now new, .active _ _ expires => if now.millis < expires.millis then .ok [.refreshed new] else .error .expired
  | .invalidate, .active .. | .endedThere, .active .. => .ok [.invalidated]
  | .expire now, .active _ _ expires => if expires.millis ≤ now.millis then .ok [.expired] else .error .stillValid
  | _, .none => .error .noActiveSession
  | _, .expired => .error .expired
  | _, .invalidated => .error .invalidated

/-- Nobody can say himself who he is: the program begins a session, once the sign-in server has
told it. It also ends one when that server says so. A person can only sign out. -/
def SessionCommand.giver : SessionCommand → Actor
  | .invalidate => .person
  | .create .. | .refresh .. | .expire _ | .endedThere => .program

def sessions : Area SessionCommand Session SessionEvent SessionRefusal where
  kind := "session"
  decider := ⟨Session.decide, Session.evolve, .none⟩
  giver := SessionCommand.giver

/-- How long a session lasts. After that the person is sent to the sign-in server, which may
know him still and send him back at once. -/
def Session.lasts : Nat := 12 * 60 * 60 * 1000

/-- Who is signed in at a time. A session whose time is over counts no more, whether or
not that has been written. -/
def Session.userAt (session : Session) (now : Time) : Option UserId :=
  match session with
  | .active user _ expires => if now.millis < expires.millis then some user else Option.none
  | _ => Option.none

end Ironstar
