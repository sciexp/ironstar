import Ironstar.Keys

/-!
# Keys, tried on examples
-/
namespace Ironstar.TriedKeys
open Ironstar

/-- The rights of an invented program. `old` was one once: keys still name it, and it is not declared any more. -/
inductive May where | read | ask | answer | old
  deriving DecidableEq, Repr
/-- What it declares now. -/
def declared : List (May × Tick) := [(.read, .set), (.ask, .unset), (.answer, .ownOnly)]

def ada : UserId := ⟨"ada"⟩
def ben : UserId := ⟨"ben"⟩
def all_ : UserId → MayEnter := fun _ => ⟨true, false⟩
def nobody : UserId → MayEnter := fun _ => ⟨false, true⟩
/-- He had lost the right to come in, and has it again. -/
def again : UserId → MayEnter := fun _ => ⟨true, true⟩
def go : CommandId := .given ada "1"
def painters : Key May := .made ada "painter" (.only [.read, .ask]) false (some ⟨90⟩)
def open_ : Key May := .made ada "mine" .all true none
def make (name : String) (scope : Scope May) (ends : Option Time) : KeyCommand May := .make ada name scope false ends ⟨10⟩

-- What can be made.
#guard Key.decide (make "painter" (.only [.read]) (some ⟨11⟩)) .none matches .ok [.made _ "painter" _ false (some ⟨11⟩)]
#guard Key.decide (make "painter" .all none) .none matches .ok [_]
#guard Key.decide (make "  " .all none) .none matches .error .noName
#guard Key.decide (make "painter" (.only []) none) .none matches .error .mayNothing
#guard Key.decide (make "painter" .all (some ⟨10⟩)) .none matches .error .endedBefore
#guard Key.decide (make "again" .all none) painters matches .error .exists_
#guard Key.decide (make "again" .all none) (.ended ada) matches .error .exists_
#guard Key.decide .end_ painters matches .ok [.ended]
#guard Key.decide .end_ (.ended ada : Key May) matches .ok []
#guard Key.decide .end_ (.none : Key May) matches .error .noKey

-- Its time: until just before the end; one without an end stays.
#guard [89, 90].map (fun t => (painters.principal "h" ⟨t⟩ all_).isSome) = [true, false]
#guard (open_.principal "h" ⟨1000000⟩ all_).isSome
-- Ended, unknown, and one of a person who may not come in any more.
#guard ((painters.evolve .ended).principal "h" ⟨1⟩ all_).isNone
#guard ((Key.none : Key May).principal "h" ⟨1⟩ all_).isNone
#guard (open_.principal "h" ⟨1⟩ nobody).isNone
-- He gets the right back, and his old keys stay closed.
#guard (open_.principal "h" ⟨1⟩ again).isNone
-- A principal by a key brings along what it was made with.
#guard open_.principal "h" ⟨1⟩ all_ = some ⟨ada, .key "h" .all true⟩
#guard painters.principal "h" ⟨1⟩ all_ = some ⟨ada, .key "h" (.only [.read, .ask]) false⟩

-- What a key has of read, ask, answer and old: "everything" is not what takes its own tick, and not what is not declared.
def has (scope : Scope May) : List Bool := [May.read, .ask, .answer, .old].map (scope.whatItHas declared).has
#guard has .all = [true, true, false, false]
#guard has (.only [.answer]) = [false, false, true, false]
#guard has (.only [.read, .old]) = [true, false, false, true]
-- Also where no right takes its own tick.
#guard ((Scope.all : Scope May).whatItHas [(.read, .set)]).has .old = false
-- A right that is declared twice, once with its own tick, takes it.
#guard [[(May.read, Tick.set), (.read, .ownOnly)], [(.read, .ownOnly), (.read, .set)]].map (fun l => (Scope.all.whatItHas l).has .read) = [false, false]

def by_ (key : Key May) (needs : Needs May) : Bool := key.takes declared "h" go needs ⟨1⟩ all_
#guard [Needs.right .read, .right .ask, .right .answer, .page, .proof].map (by_ painters) = [true, true, false, false, false]
#guard [Needs.right .read, .right .ask, .right .answer, .page, .proof].map (by_ open_) = [true, true, false, false, false]
-- Whatever a key has, what belongs to the page is closed to it.
#guard [Needs.page, .proof].map ((Principal.mk ada (.key "h" (.all : Scope May) true)).may go) = [false, false]
-- A key ends none, also not itself.
#guard [Needs.endKey ada, .endKey ben].map (by_ open_) = [false, false]

-- On the page: a proof is for one command, and he ends his own keys only.
def onPage (proved : Option CommandId) (needs : Needs May) : Bool := (Principal.mk ada (.page proved)).may go needs
#guard [none, some (.given ada "2"), some go].map (onPage · .proof) = [false, false, true]
#guard [Needs.right .answer, .page, .endKey ada, .endKey ben].map (onPage none) = [true, true, true, false]
#guard (make "painter" .all none).needs ada = .proof
#guard (KeyCommand.end_ : KeyCommand May).needs ada = .endKey ada

-- One command is written before the end and one after it, though both were asked for before.
def underWay : List (KeyMoment May) := [.command (.given ada "1") (.right .ask) ⟨1⟩ all_, .ofKey .ended, .command (.given ada "2") (.right .ask) ⟨1⟩ all_]
#guard writtenBy declared "h" painters underWay = [.given ada "1"]
#guard (endAll [painters, open_, .none]).all fun key => (key.principal "h" ⟨1⟩ all_).isNone
#guard Principal.asksEvery = 30000

end Ironstar.TriedKeys
