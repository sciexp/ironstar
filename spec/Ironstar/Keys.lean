import Ironstar.People

/-!
# Keys

A person makes keys for himself. Whoever holds one acts as that person: at the command line,
or an agent to which it was given. A key is known by the hash of its text; the text itself is
shown once and kept nowhere. What a program lets people do beyond ironstar's own rights it
names itself: `ρ` stands for the rights of that program.
-/
namespace Ironstar

/-- What a key may do of all that its person may. -/
inductive Scope (ρ : Type) where
  /-- Everything, also what is added to the program later. What takes its own tick is not in it:
  see `Scope.whatItHas`. -/
  | all
  /-- Only this. What is added later is closed to it. -/
  | only (rights : List ρ)
  deriving DecidableEq, Repr

/-- How a right of the program gets into a key, on the page where a person makes one. -/
inductive Tick where
  /-- It is ticked in the form for a new key, so the key has it unless he takes the tick off. -/
  | set
  /-- It is not ticked there. He ticks it, or "everything", which contains it. -/
  | unset
  /-- It is not ticked there, and only his own tick on it gives it. -/
  | ownOnly
  deriving DecidableEq, Repr

inductive KeyCommand (ρ : Type) where
  /-- Asked for on the page, after a fresh proof that it is he. `alone`: he says that one run uses it at
  a time, so that a new run may speak for an earlier one, which cannot be alive any more. Nothing of this
  can be changed later; he makes another key. -/
  | make (person : UserId) (name : String) (scope : Scope ρ) (alone : Bool) (ends : Option Time) (now : Time)
  | end_
  deriving DecidableEq, Repr

/-- In the log, which is never erased. The key itself is not said in it. Its hash is the name of
the stream, and nobody finds the key from that. -/
inductive KeyEvent (ρ : Type) where
  | made (person : UserId) (name : String) (scope : Scope ρ) (alone : Bool) (ends : Option Time)
  | ended
  deriving DecidableEq, Repr

inductive KeyRefusal where
  /-- In all lists he sees his keys by their names. -/
  | noName
  /-- It could do nothing. -/
  | mayNothing
  /-- Its end lies in the past. -/
  | endedBefore
  /-- The stream has a key already. Two keys never have one hash. -/
  | exists_
  | noKey
  deriving DecidableEq, Repr

inductive Key (ρ : Type) where
  | none
  | made (person : UserId) (name : String) (scope : Scope ρ) (alone : Bool) (ends : Option Time)
  | ended (person : UserId)
  deriving DecidableEq, Repr

variable {ρ : Type}

instance : IsFinal (KeyEvent ρ) where
  isFinal
    | .ended => true
    | _ => false

/-- An event that does not fit changes nothing. -/
def Key.evolve : Key ρ → KeyEvent ρ → Key ρ
  | .none, .made person name scope alone ends => .made person name scope alone ends
  | .made person .., .ended => .ended person
  | key, _ => key

/-- Ending is never refused to whoever may ask for it, and may be asked for twice. -/
def Key.decide : KeyCommand ρ → Key ρ → Except KeyRefusal (List (KeyEvent ρ))
  | .make person name scope alone ends now, .none =>
    if name.trimAscii.isEmpty then .error .noName
    else if (match scope with | .only [] => true | _ => false) then .error .mayNothing
    else if ends.any (·.millis ≤ now.millis) then .error .endedBefore
    else .ok [.made person name scope alone ends]
  | .make .., _ => .error .exists_
  | .end_, .made .. => .ok [.ended]
  | .end_, .ended _ => .ok []
  | .end_, .none => .error .noKey

/-- One stream for each key, named by its hash. -/
def keys : Area (KeyCommand ρ) (Key ρ) (KeyEvent ρ) KeyRefusal where
  kind := "key"
  decider := ⟨Key.decide, Key.evolve, .none⟩
  giver _ := .person

/-! ## Who comes, and by which way -/

/-- A principal is a person and the way he came. -/
inductive Way (ρ : Type) where
  /-- He is signed in, on the page. `proved` is the command for which he has just now proved
  anew that it is he. -/
  | page (proved : Option CommandId)
  /-- By a key of his: its hash, what it may do, and whether one run uses it at a time. -/
  | key (hash : String) (scope : Scope ρ) (alone : Bool)
  deriving DecidableEq, Repr

structure Principal (ρ : Type) where
  person : UserId
  way : Way ρ
  deriving DecidableEq, Repr

/-- What is known of the right of a key's person to use the program himself. -/
structure MayEnter where
  /-- He has it now. -/
  now : Bool
  /-- It was taken from him at some time after the key was made. -/
  lost : Bool
  deriving DecidableEq, Repr

/-- Whom a key lets in. Asked at every request: that it is not ended, that its time is not over,
and that its person may still use the program himself. Whoever loses that loses his keys for good: if
he gets it back, no key opens again that everybody has forgotten, and he makes new ones. -/
def Key.principal (key : Key ρ) (hash : String) (now : Time) (standing : UserId → MayEnter) : Option (Principal ρ) :=
  match key with
  | .made person _ scope alone ends =>
    if ends.all (now.millis < ·.millis) ∧ (standing person).now ∧ !(standing person).lost then some ⟨person, .key hash scope alone⟩
    else Option.none
  | _ => Option.none

/-- What a command needs. Every command says it; there is none without. -/
inductive Needs (ρ : Type) where
  /-- One of the program's rights. On the page a person has them all. -/
  | right (right : ρ)
  /-- To be done on the page only, by the person himself. -/
  | page
  /-- And only after he has proved anew that it is he. -/
  | proof
  /-- Ending a key of this person. He does it himself, on the page. -/
  | endKey (person : UserId)
  deriving DecidableEq, Repr

def Scope.has [DecidableEq ρ] : Scope ρ → ρ → Bool
  | .all, _ => true
  | .only rights, right => rights.contains right

/-- What a key has of the rights that the program declares now; by this it is judged, not by what
was stored. "Everything" is each declared right but those that take their own tick, also for a key that is
older than the right. What the program does not declare is not in it. A right that is declared twice, once
with its own tick, takes it. A list of rights stays as it is. -/
def Scope.whatItHas [DecidableEq ρ] (declared : List (ρ × Tick)) : Scope ρ → Scope ρ
  | .all => .only ((declared.map (·.1)).filter fun right => (right, Tick.ownOnly) ∉ declared)
  | .only rights => .only rights

/-- The same principal with what his key has now. -/
def Principal.withWhatItHas [DecidableEq ρ] (declared : List (ρ × Tick)) (principal : Principal ρ) : Principal ρ :=
  match principal.way with
  | .page _ => principal
  | .key hash scope alone => { principal with way := .key hash (scope.whatItHas declared) alone }

/-- Whether a principal may give this command. -/
def Principal.may [DecidableEq ρ] (principal : Principal ρ) (command : CommandId) : Needs ρ → Bool
  | .right right => match principal.way with
    | .page _ => true
    | .key _ scope _ => scope.has right
  | .page => match principal.way with
    | .page _ => true
    | .key .. => false
  | .proof => match principal.way with
    | .page proved => proved = some command
    | .key .. => false
  | .endKey person => match principal.way with
    | .page _ => principal.person = person
    | .key .. => false

/-- What the commands about keys need. Making one asks for a proof: a minute at somebody's open
session would otherwise be enough for access that lasts. Ending must be quick, and asks for none. -/
def KeyCommand.needs (command : KeyCommand ρ) (owner : UserId) : Needs ρ :=
  match command with
  | .make .. => .proof
  | .end_ => .endKey owner

/-! ## While something is under way

Between the request and the moment at which its command is written the key can end. The key is
therefore read once more in the same step in which the command is written, and so is the right of its person: the database lets
one writer in at a time, so its end comes before that step or after it. What stood in a request
decides nothing. -/

/-- What happens to one key, in the order in which it is written. -/
inductive KeyMoment (ρ : Type) where
  | ofKey (event : KeyEvent ρ)
  /-- A command that came by this key is written now, if it may be. -/
  | command (id : CommandId) (needs : Needs ρ) (now : Time) (standing : UserId → MayEnter)

/-- Whether a command by this key is written, by a program that declares these rights. -/
def Key.takes [DecidableEq ρ] (declared : List (ρ × Tick)) (key : Key ρ) (hash : String) (id : CommandId) (needs : Needs ρ)
    (now : Time) (standing : UserId → MayEnter) : Bool :=
  (key.principal hash now standing).any fun principal => (principal.withWhatItHas declared).may id needs

/-- What is written by a key from now on. -/
def writtenBy [DecidableEq ρ] (declared : List (ρ × Tick)) (hash : String) : Key ρ → List (KeyMoment ρ) → List CommandId
  | _, [] => []
  | key, .ofKey event :: rest => writtenBy declared hash (key.evolve event) rest
  | key, .command id needs now standing :: rest =>
    (if key.takes declared hash id needs now standing then [id] else []) ++ writtenBy declared hash key rest

/-- An open page or stream of events gets nothing by itself: it asks at least this often whether
it still may. So after its key has ended it learns nothing for longer than that. -/
def Principal.asksEvery : Nat := 30 * 1000

/-- After an older copy was put back, a key that was ended since the copy would open again. So
every key is ended then, like every session. -/
def endAll (all : List (Key ρ)) : List (Key ρ) := all.map (·.evolve .ended)

end Ironstar
