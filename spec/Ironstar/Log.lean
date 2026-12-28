import Ironstar.Names
import Ironstar.Decider

/-!
# The log

The only place where what happened is kept. Everything else can be built from it.

First the log as a value, with functions that can be run. Then `LogStore`: what a
program that keeps the log must offer, and what it owes when things go wrong.
-/
namespace Ironstar

variable {Command State Event Refusal : Type}

/-- An event as the log keeps it. -/
structure Recorded (Event : Type) where
  position : Position
  stream : StreamId
  /-- The version of the stream with this event: 1 for the first. -/
  version : Version
  command : CommandId
  /-- A checksum over the request that brought the command, as it was sent: its route and
  its body. Empty where no request brought it. -/
  request : String
  time : Time
  event : Event
  deriving DecidableEq, Repr

structure Log (Event : Type) where
  life : Life
  events : List (Recorded Event)
  deriving DecidableEq, Repr

/-- A request to add what was decided. All its events belong to one stream and are
kept together or not at all. There is no request without events. -/
structure Append (Event : Type) where
  stream : StreamId
  /-- The life of the log, and the version of the stream, that the decision was
  made on. The number alone could stand for other events after a restore. -/
  life : Life
  expected : Version
  command : CommandId
  request : String
  events : List Event
  notEmpty : events ≠ []

/-- Where the last event of a command stands. -/
structure Receipt where
  place : Place
  version : Version
  deriving DecidableEq, Repr

inductive Appended where
  | saved (receipt : Receipt)
  /-- This command was saved earlier on this stream, and nothing was added now.
  Within one life the receipt is the first one. What was saved then may differ from
  this request: whoever needs the events reads them. `Log.before` looks at that
  difference, for the commands of a person, before anything is decided. -/
  | known (receipt : Receipt)
  /-- Someone else has written since the decision was made. Decide again. -/
  | conflict (actual : Version)
  /-- The stream has ended. -/
  | closed
  /-- The decision was made on another life of the log, or on more events than the
  stream holds. Read again, then decide again. -/
  | otherLog (life : Life)
  deriving DecidableEq, Repr

namespace Log

/-- The position of the last event; 0 if there is none. -/
def lastPosition (log : Log Event) : Position :=
  (log.events.getLast?.map (·.position)).getD 0

/-- Everything a reader has seen who has read to the end. -/
def last (log : Log Event) : Place := ⟨log.life, log.lastPosition⟩

/-- The events of one stream, to decide on. -/
def ofStream (log : Log Event) (stream : StreamId) : List (Recorded Event) :=
  log.events.filter (·.stream = stream)

/-- A stream as it was read: its events, and the life of the log they belong to. -/
structure StreamRead (Event : Type) where
  life : Life
  events : List (Recorded Event)
  deriving DecidableEq, Repr

def read (log : Log Event) (stream : StreamId) : StreamRead Event :=
  ⟨log.life, log.ofStream stream⟩

def versionOf (log : Log Event) (stream : StreamId) : Version :=
  (log.ofStream stream).length

def isClosed [IsFinal Event] (log : Log Event) (stream : StreamId) : Bool :=
  (log.ofStream stream).any (IsFinal.isFinal ·.event)

/-- The receipt of a command that was saved on this stream, if it was. Here an id counts
within its stream: the same id on two streams means two commands. That is right for a
step of the program, which names its stream itself. A person's command is looked for in
the whole log first, by `Log.before`. -/
def StreamRead.receiptOf (read : StreamRead Event) (command : CommandId) : Option Receipt :=
  (read.events.filter (·.command = command)).getLast?.map
    fun r => ⟨⟨read.life, r.position⟩, r.version⟩

/-- The events of a request as the log will keep them. -/
def record (log : Log Event) (a : Append Event) (now : Time) : List (Recorded Event) :=
  a.events.mapIdx fun i event =>
    { position := log.lastPosition + i + 1
      stream := a.stream
      version := a.expected + i + 1
      command := a.command
      request := a.request
      time := now
      event }

/-- Adds a request, or says why not. A known command is recognized first, because a
repetition would otherwise be told of a conflict with itself, or that the stream it
closed is closed. The first request with an id counts: another one with the same id
adds nothing, even if its events differ. So whoever gives commands must never use an
id for a second one. -/
def append [IsFinal Event] (log : Log Event) (a : Append Event) (now : Time) : Log Event × Appended :=
  match (log.read a.stream).receiptOf a.command with
  | some receipt => (log, .known receipt)
  | none =>
    if a.life ≠ log.life ∨ log.versionOf a.stream < a.expected then (log, .otherLog log.life)
    else if log.isClosed a.stream then (log, .closed)
    else if a.expected < log.versionOf a.stream then (log, .conflict (log.versionOf a.stream))
    else
      ( { log with events := log.events ++ log.record a now }
      , .saved ⟨⟨log.life, log.lastPosition + a.events.length⟩, a.expected + a.events.length⟩ )

end Log

inductive ReadAfter (Event : Type) where
  | events (events : List (Recorded Event))
  /-- The place belongs to another life, or lies beyond the end: the reader's
  events are not this log's. He throws away what he built, and reads from the
  beginning of the life named here. -/
  | startAgain (life : Life)
  deriving DecidableEq, Repr

/-- What was added after a place, in order. A new reader starts at position 0. -/
def Log.after (log : Log Event) (place : Place) : ReadAfter Event :=
  if place.life = log.life ∧ place.position ≤ log.lastPosition then
    .events (log.events.filter (place.position < ·.position))
  else .startAgain log.life

/-! ## A command that is sent again

A page that gets no answer sends its request again by itself. If the first one was
saved, the second must not be decided: on a stream it would meet its own events, and a
command that begins something would begin a second one. -/

/-- A command as it is sent: its id, and a checksum over the request, route and body. The
server makes the id and puts it into the form of a page, one for each form in each window.
The form sends it with the request and with every repetition, and takes another one when
it has heard that the command was saved. The checksum is not taken over the command, into
which the server may have put an id of its own making. -/
structure Sent where
  id : CommandId
  request : String
  deriving DecidableEq, Repr

/-- What the log holds under the id of a command. -/
inductive Before (Event : Type) where
  /-- Nothing. The command is decided. -/
  | never
  /-- The same request, saved: these are its events, in their stream. Nothing is decided
  and nothing is added, and the sender is answered as the first time. -/
  | same (stream : StreamId) (events : List (Recorded Event))
  /-- Another request. It is refused, and its sender is told that the earlier one was
  saved: an id stands for one request. -/
  | another
  deriving DecidableEq, Repr

/-- Looks for the id of a command in the whole log, and not in one stream: a command that
begins something is given a new stream each time it comes, so its repetition names
another stream than the first. The id holds the person, so the same value from two
persons stands for two commands. A step of the program is not looked for here.

Only what was saved can be found. A command that was refused, or had nothing to do, left
nothing: it is decided again when it comes again, and its id can then stand for another
request.

A request is for one kind of stream. An id that is found on a stream of another kind was
not sent with this request, whatever its checksum says. -/
def Log.before (log : Log Event) (kind : String) (sent : Sent) : Before Event :=
  match sent.id with
  | .step _ => .never
  | .given .. =>
    match log.events.filter (·.command = sent.id) with
    | [] => .never
    | first :: rest =>
      if first.request = sent.request ∧ first.stream.kind = kind then .same first.stream (first :: rest)
      else .another

/-! ## From a command to a request -/

/-- What becomes of a command once its stream is read. -/
inductive Decided (Event Refusal : Type) where
  /-- It was saved earlier, and is not decided again. -/
  | known (receipt : Receipt)
  | refused (reason : Refusal)
  /-- Nothing is saved, not even the id. A repetition is decided anew, as after a
  refusal, and may then have an effect. -/
  | nothingToDo
  | append (request : Append Event)

/-- Decides a command on exactly the events that were read, and names their number
as the version. So the version cannot be looked up later, when another decision
may already stand in between.

A command that is among the events is not decided again. Its sender may repeat it
because the answer was lost, and by its own events it could now be refused. -/
def decideOn (d : Decider Command State Event Refusal)
    (stream : StreamId) (read : Log.StreamRead Event) (id : CommandId) (command : Command)
    (request : String := "") : Decided Event Refusal :=
  match read.receiptOf id with
  | some receipt => .known receipt
  | none =>
    match d.decide command (d.replay (read.events.map (·.event))) with
    | .error reason => .refused reason
    | .ok [] => .nothingToDo
    | .ok (e :: es) => .append
        { stream, life := read.life, expected := read.events.length, command := id, request
          events := e :: es
          notEmpty := List.cons_ne_nil e es }

/-! ## What a program that keeps the log offers -/

/-- The store cannot be reached, or its answer was lost. After an append the events
may be saved or not. The caller sends the same request again, or, if it no longer
has the request, reads and decides again with the same command id. -/
inductive NoAnswer where
  | noAnswer
  deriving DecidableEq, Repr

/-- `Effect` stands for whatever running an operation takes. Each operation behaves
as the function of the same name in `Log`, on one log that all callers share.
`append` also starts the workflows that its events ask for, in the same transaction
(`File.append` in `Workflow`).

**What it owes when something goes wrong**

- *Someone is killed during an append:* all events of the request are saved, or
  none.
- *An answer is lost:* the same request can be sent again, any number of times. It
  takes effect once, and the answer is the receipt of the first time.
- *Two append at once:* one is wholly before the other. No event becomes visible
  after another that has a higher position.
- *It has answered `saved`:* the events survive the end of the program, and are
  never changed or removed.

**What it cannot see to itself**

- Whoever puts back an older copy of the log gives it a new `Life` before anyone
  reads it or adds to it. The name is copied with the log, so the copy still
  carries the old one.

It owes nothing about how soon a reader learns of a new event. -/
structure LogStore (Effect : Type → Type) (Event : Type) where
  append : Append Event → Effect (Except NoAnswer Appended)
  read : StreamId → Effect (Except NoAnswer (Log.StreamRead Event))
  after : Place → Effect (Except NoAnswer (ReadAfter Event))
  last : Effect (Except NoAnswer Place)

end Ironstar
