import Ironstar.Area

/-!
# Sign-in

A session begins when a provider has said who somebody is, and it ends when he signs out
or when its time is over.
-/
namespace Ironstar

inductive Provider where
  | gitHub
  | google
  deriving DecidableEq, Repr

structure UserId where
  val : String
  deriving DecidableEq, Repr

/-- Where a session was begun from. -/
structure SessionMetadata where
  ipAddress : Option String
  userAgent : Option String
  deriving DecidableEq, Repr

inductive SessionCommand where
  | create (user : UserId) (provider : Provider) (expires : Time) (metadata : SessionMetadata)
  | refresh (expires : Time)
  /-- Signing out. -/
  | invalidate
  /-- Says that the time is over. -/
  | expire (now : Time)
  deriving DecidableEq, Repr

inductive SessionEvent where
  | created (user : UserId) (provider : Provider) (expires : Time) (metadata : SessionMetadata)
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
  | active (user : UserId) (expires : Time)
  | expired
  | invalidated
  deriving DecidableEq, Repr

instance : IsFinal SessionEvent where
  isFinal
    | .expired | .invalidated => true
    | _ => false

/-- An event that does not fit changes nothing. -/
def Session.evolve : Session → SessionEvent → Session
  | .none, .created user _ expires _ => .active user expires
  | .active user _, .refreshed expires => .active user expires
  | .active _ _, .invalidated => .invalidated
  | .active _ _, .expired => .expired
  | session, _ => session

def Session.decide : SessionCommand → Session → Except SessionRefusal (List SessionEvent)
  | .create user provider expires metadata, .none => .ok [.created user provider expires metadata]
  | .create .., .active _ _ => .error .alreadyActive
  | .refresh expires, .active _ _ => .ok [.refreshed expires]
  | .invalidate, .active _ _ => .ok [.invalidated]
  | .expire now, .active _ expires => if expires.millis ≤ now.millis then .ok [.expired] else .error .stillValid
  | _, .none => .error .noActiveSession
  | _, .expired => .error .expired
  | _, .invalidated => .error .invalidated

/-- Nobody can say himself who he is: the program begins a session, once the provider has
told it. A person can only sign out. -/
def SessionCommand.giver : SessionCommand → Actor
  | .invalidate => .person
  | .create .. | .refresh _ | .expire _ => .program

def sessions : Area SessionCommand Session SessionEvent SessionRefusal where
  kind := "session"
  decider := ⟨Session.decide, Session.evolve, .none⟩
  giver := SessionCommand.giver

/-- Who is signed in at a time. A session whose time is over counts no more, whether or
not that has been written. -/
def Session.userAt (session : Session) (now : Time) : Option UserId :=
  match session with
  | .active user expires => if now.millis < expires.millis then some user else Option.none
  | _ => Option.none

end Ironstar
