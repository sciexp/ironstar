import Ironstar.Session

/-!
# Sign-in, tried, and its flows
-/
namespace Ironstar.TriedSession

def ada : UserId := ⟨"ada"⟩
def there : Account := ⟨"https://auth.example.org", "7f3a"⟩
def by_ (stream : String) (n : Nat) (command : SessionCommand) : Deed SessionCommand :=
  { stream, command, id := match command.giver with | .person => .given ⟨"ada"⟩ s!"{n}" | .program => .step s!"{n}" }

def signsOut : Course SessionCommand := ⟨"Signing in, and signing out",
  [by_ "s1" 1 (.create ada there ⟨30⟩), by_ "s1" 2 (.refresh ⟨29⟩ ⟨40⟩), by_ "s1" 3 .invalidate, by_ "s1" 4 (.refresh ⟨33⟩ ⟨50⟩)]⟩
def timeIsOver : Course SessionCommand := ⟨"The time is over, and the person signs in again",
  [by_ "s1" 1 (.create ada there ⟨30⟩), by_ "s1" 2 (.expire ⟨29⟩), by_ "s1" 3 (.refresh ⟨30⟩ ⟨60⟩), by_ "s1" 4 (.expire ⟨30⟩),
   by_ "s1" 5 .invalidate, by_ "s2" 6 (.create ada there ⟨60⟩)]⟩
def twoDevices : Course SessionCommand := ⟨"Two devices: signing out of one leaves the other",
  [by_ "s1" 1 (.create ada there ⟨30⟩), by_ "s2" 2 (.create ada there ⟨35⟩), by_ "s1" 3 .invalidate]⟩
def courses := [signsOut, timeIsOver, twoDevices]

def answers (c : Course SessionCommand) := (sessions.play c).map (·.answer)
def after (c : Course SessionCommand) := ((sessions.play c).getLast?.map (·.page)).getD []

#guard answers signsOut = [.wrote [.created ada there ⟨30⟩], .wrote [.refreshed ⟨40⟩], .wrote [.invalidated], .refused .invalidated]
#guard answers timeIsOver = [.wrote [.created ada there ⟨30⟩], .refused .stillValid, .refused .expired, .wrote [.expired], .refused .expired,
  .wrote [.created ada there ⟨60⟩]]
#guard after twoDevices = [("s1", .invalidated), ("s2", .active ada there ⟨35⟩)]

-- A person cannot say himself who he is.
#guard (sessions.give ⟨⟨"first"⟩, []⟩ "s1" (.given ⟨"ada"⟩ "1") (.create ada there ⟨30⟩) ⟨0⟩).2 = .notYours
-- Signed out at the sign-in server: the program ends the session, and a person cannot pretend it.
#guard Session.decide .endedThere (.active ada there ⟨30⟩) matches .ok [.invalidated]
#guard SessionCommand.endedThere.giver = .program
-- Before the time, at it, and after a new time.
#guard [29, 30].map (fun t => (Session.active ada there ⟨30⟩).userAt ⟨t⟩) = [some ada, none]
#guard ((Session.active ada there ⟨30⟩).evolve (.refreshed ⟨40⟩)).userAt ⟨35⟩ = some ada
-- Nothing brings an ended session back.
#guard [.invalidated, .expired].all fun e => ((sessions.decider.replay [.created ada there ⟨30⟩, e, .created ada there ⟨60⟩,
  .refreshed ⟨90⟩]).userAt ⟨20⟩) = none
-- As it is today: a refresh can also shorten the time.
#guard ((Session.active ada there ⟨30⟩).evolve (.refreshed ⟨5⟩)).userAt ⟨10⟩ = none

end Ironstar.TriedSession
