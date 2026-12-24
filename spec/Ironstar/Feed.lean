import Ironstar.Log

/-!
# What a page shows, and what wakes it

A page is built from the log and from nothing else. A wake only says "look again".
What is never stored has a way of its own, `Live`, and is no part of the page.
-/
namespace Ironstar

variable {State Event : Type}

/-! ## The page -/

/-- What is shown, and how much of the log it was built from. The view is given
every event with its stream, and leaves out what does not concern it. -/
structure Page (State : Type) where
  place : Place
  state : State
  deriving DecidableEq, Repr

/-- A page that has seen nothing of this life. -/
def Page.blank (v : View State (Recorded Event)) (life : Life) : Page State :=
  ⟨⟨life, 0⟩, v.initial⟩

/-- Adds events to a page. Its new place is that of the last one it was given, and is
never asked for separately: an event saved between two questions would be skipped. -/
def Page.add (v : View State (Recorded Event)) (page : Page State) (later : List (Recorded Event)) :
    Page State :=
  { place := { page.place with position := (later.getLast?.map (·.position)).getD page.place.position }
    state := v.resume page.state later }

/-- Reads on from where the page is. If its place is not one of this log, what it
shows is thrown away and built again from the beginning. It asks the log nothing but
`after`. -/
def Page.look (v : View State (Recorded Event)) (log : Log Event) (page : Page State) : Page State :=
  match log.after page.place with
  | .events later => page.add v later
  | .startAgain life =>
    match log.after ⟨life, 0⟩ with
    | .events all => (Page.blank v life).add v all
    | .startAgain _ => Page.blank v life

/-- A page may be sent finished, and an old one may arrive late. Of two pages of one
life the one that has read further is shown. A page of another life is always taken:
the program is stopped while a log is put back, so nothing of the former life is
still on its way. -/
def Page.newest (shown arrived : Page State) : Page State :=
  if arrived.place.life = shown.place.life ∧ arrived.place.position ≤ shown.place.position
  then shown else arrived

/-! ## The wake -/

/-- What a page follows: one stream, or all streams of a kind. -/
inductive Interest where
  | stream (id : StreamId)
  | kind (name : String)
  deriving DecidableEq, Repr

def Interest.covers : Interest → StreamId → Bool
  | .stream id, changed => id = changed
  | .kind name, changed => name = changed.kind

/-- Who is woken when a stream has changed. -/
def woken {Reader : Type} (followers : List (Reader × List Interest)) (changed : StreamId) :
    List Reader :=
  (followers.filter fun f => f.2.any (·.covers changed)).map (·.1)

/-- "Look again", and nothing more. `wait` gives back nothing, so nobody can take an
event from it, and nothing it does can make a page wrong.

**What it owes:** nothing. It may lose a wake, repeat it, or bring it late.
**What it must never do:** let `wake` wait for a reader. A slow page would hold up
whoever saves.

**What whoever serves a page owes,** so that the page becomes current all the same:
it looks once when the page connects, after it has begun to listen; and it looks
from time to time without having been woken. The second alone is enough, and the
first makes it quick. -/
structure Wake (Effect : Type → Type) where
  wake : StreamId → Effect Unit
  wait : List Interest → Effect Unit

/-! ## What is never stored -/

/-- The latest value of something that passes, such as the progress of a run or words
as they come. **It owes nothing:** a value may be lost, and there is no way to ask
for an earlier one. Whatever must not be lost belongs in the log. The key says of
what it is the value: for progress the run and the attempt, or the "80 %" of one
attempt would stand beside the next. -/
structure Live (Effect : Type → Type) (Key Value : Type) where
  tell : Key → Value → Effect Unit
  latest : Key → Effect (Option Value)

/-- A page with a passing value beside it. The value is shown only while the page
itself says that there is something to wait for. So "80 %" cannot follow an end. -/
def Page.beside {Value : Type} (page : Page State) (goesOn : State → Bool)
    (value : Option Value) : State × Option Value :=
  (page.state, if goesOn page.state then value else none)

end Ironstar
