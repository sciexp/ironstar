import Ironstar.Door
import Ironstar
import Lean.Data.Json
open Ironstar TriedData Lean

/-! Prints cases, one JSON object in a line, each with the answer of the Lean. The Rust is given
the same and must answer the same. Without an argument: descriptions of data, and data sets with the
answer of `Shape.accept`. With one: `todo`, `session`, `workspace` and `analytics` are lists of
commands and of events with what comes of them, `run` also what the workflow does then, `door` and
`key` sign-in, rights and keys, `name` the short texts, `sent` commands that come again under
their ids, and `ingestion` requests to bring in datasets, with the versions that come of them. An argument that is none of these prints
the data sets. -/

namespace Sha256

def k : Array UInt32 := #[
  0x428a2f98,0x71374491,0xb5c0fbcf,0xe9b5dba5,0x3956c25b,0x59f111f1,0x923f82a4,0xab1c5ed5,
  0xd807aa98,0x12835b01,0x243185be,0x550c7dc3,0x72be5d74,0x80deb1fe,0x9bdc06a7,0xc19bf174,
  0xe49b69c1,0xefbe4786,0x0fc19dc6,0x240ca1cc,0x2de92c6f,0x4a7484aa,0x5cb0a9dc,0x76f988da,
  0x983e5152,0xa831c66d,0xb00327c8,0xbf597fc7,0xc6e00bf3,0xd5a79147,0x06ca6351,0x14292967,
  0x27b70a85,0x2e1b2138,0x4d2c6dfc,0x53380d13,0x650a7354,0x766a0abb,0x81c2c92e,0x92722c85,
  0xa2bfe8a1,0xa81a664b,0xc24b8b70,0xc76c51a3,0xd192e819,0xd6990624,0xf40e3585,0x106aa070,
  0x19a4c116,0x1e376c08,0x2748774c,0x34b0bcb5,0x391c0cb3,0x4ed8aa4a,0x5b9cca4f,0x682e6ff3,
  0x748f82ee,0x78a5636f,0x84c87814,0x8cc70208,0x90befffa,0xa4506ceb,0xbef9a3f7,0xc67178f2]

def rotr (x : UInt32) (n : UInt32) : UInt32 := (x >>> n) ||| (x <<< (32 - n))

def digest (text : String) : String := Id.run do
  let mut bytes := text.toUTF8.data
  let bits := bytes.size * 8
  bytes := bytes.push 0x80
  while bytes.size % 64 ≠ 56 do bytes := bytes.push 0
  for i in [0:8] do bytes := bytes.push (bits >>> (8 * (7 - i))).toUInt8
  let mut h : Array UInt32 := #[0x6a09e667,0xbb67ae85,0x3c6ef372,0xa54ff53a,0x510e527f,0x9b05688c,0x1f83d9ab,0x5be0cd19]
  for block in [0:bytes.size / 64] do
    let mut w : Array UInt32 := #[]
    for i in [0:16] do
      let at_ (j : Nat) : UInt32 := (bytes[block * 64 + i * 4 + j]!).toUInt32
      w := w.push ((at_ 0 <<< 24) ||| (at_ 1 <<< 16) ||| (at_ 2 <<< 8) ||| at_ 3)
    for i in [16:64] do
      let a := w[i - 15]!; let b := w[i - 2]!
      w := w.push (w[i - 16]! + (rotr a 7 ^^^ rotr a 18 ^^^ (a >>> 3)) + w[i - 7]! + (rotr b 17 ^^^ rotr b 19 ^^^ (b >>> 10)))
    let mut v := h
    for i in [0:64] do
      let e := v[4]!; let a := v[0]!
      let t1 := v[7]! + (rotr e 6 ^^^ rotr e 11 ^^^ rotr e 25) + ((e &&& v[5]!) ^^^ (~~~e &&& v[6]!)) + k[i]! + w[i]!
      let t2 := (rotr a 2 ^^^ rotr a 13 ^^^ rotr a 22) + ((a &&& v[1]!) ^^^ (a &&& v[2]!) ^^^ (v[1]! &&& v[2]!))
      v := #[t1 + t2, a, v[1]!, v[2]!, v[3]! + t1, e, v[5]!, v[6]!]
    h := (h.zip v).map fun (x, y) => x + y
  let hex (x : UInt32) : String :=
    let d := Nat.toDigits 16 x.toNat
    String.ofList (List.replicate (8 - d.length) '0' ++ d)
  return String.join (h.toList.map hex)

end Sha256

def fact : Lacking → String
  | .owner => "owner" | .anyFile => "the source files" | .anyColumn => "the columns" | .key => "key"
  | .origin i => s!"origin of file {i}" | .checksum i => s!"checksum of file {i}"
  | .license i => s!"license of file {i}" | .downloaded i => s!"download day of file {i}"
  | .unit c => s!"unit of {c}" | .meaning c => s!"meaning of {c}" | .release c => s!"release of the codes in {c}"

def listed (items : List String) : String := ", ".intercalate items

def answer {shape : Shape DayCount Nat} : Except (Refused Nat) (DataSet shape) → String
  | .ok set => "accepted: " ++ listed (set.rows.map fun r => s!"{r.day} {r.count}")
  | .error (.lacking facts) => "not known: " ++ listed (facts.map fact)
  | .error .otherFiles => "the files differ from the description in number, order or checksum"
  | .error (.unreadable (.noColumn name)) => s!"cannot be read, no column {name}"
  | .error (.unreadable (.cell line text)) => s!"cannot be read, line {line}: {text}"
  | .error (.twice keys) => "there twice: " ++ listed (keys.map toString)
  | .error (.leftOut keys) => "left out: " ++ listed (keys.map toString)
  | .error (.notExpected keys) => "not expected: " ++ listed (keys.map toString)

def dayJson (d : Day) : Json := Json.mkObj [("year", d.year), ("month", d.month), ("day", d.day)]
def fileJson (f : SourceFile) : Json := Json.mkObj
  [("origin", f.origin), ("checksum", f.checksum),
   ("license", match f.license with
    | none => Json.null | some .noneStated => "noneStated" | some (.stated t) => Json.mkObj [("stated", t)]),
   ("downloaded", (f.downloaded.map dayJson).getD Json.null)]
def columnJson (c : Column) : Json := Json.mkObj
  [("name", c.name), ("meaning", c.meaning),
   ("kind", match c.kind with
    | .wholeNumber => "wholeNumber" | .decimal => "decimal" | .text => "text"
    | .count => "count" | .estimate => "estimate"
    | .code r => Json.mkObj [("code", Json.mkObj [("ontology", r.ontology), ("name", r.name), ("checksum", r.checksum)])]),
   ("unit", match c.unit with
    | none => Json.null | some .none => "none" | some (.unit u) => Json.mkObj [("unit", u)])]
def filesJson (files : List SourceFile) : Json := Json.arr (files.map fileJson).toArray

def show_ (owner : String) (files : List SourceFile) (texts : List String) : String :=
  (Json.mkObj [("owner", owner), ("files", filesJson files), ("texts", Json.arr (texts.map Json.str).toArray),
    ("answer", answer (three.accept Sha256.digest owner files texts))]).compress

def showLayout (l : Layout) : String :=
  (Json.mkObj [("layout", Json.mkObj [("version", l.version), ("columns", Json.arr (l.columns.map columnJson).toArray), ("key", toJson l.key)]),
    ("answer", listed ((Description.mk "a" [file] l).lacks.map fact))]).compress

def of (text : String) : SourceFile := { file with checksum := Sha256.digest text }

def nat (n : Nat) : Json := toJson n

/-- One set is let be used again and again, by one or another who answers for it, with the table of
one or another number. The answer: what may be used in the end, and where its rows are. -/
def showAllowed (allowed : List (String × Nat)) : String := Id.run do
  let mut log : Log MayBeUsed := ⟨⟨"first"⟩, []⟩
  for (owner, table) in allowed do
    if let .ok set := three.accept Sha256.digest owner [of text] [text] then
      let command : Allow three := ⟨daysId, set, ⟨⟨daysId, table⟩, 1⟩, "a program"⟩
      if let .ok events := (Allow.decider three).decide command ((Allow.decider three).replay (log.events.map (·.event))) then
        for event in events do
          let n := log.events.length + 1
          log := { log with events := log.events ++ [⟨n, daysId.stream, n, .given ⟨"ada"⟩ s!"{n}", "", ⟨0⟩, event⟩] }
  return (Json.mkObj [("given", Json.arr (allowed.map fun (o, t) => Json.arr #[o, nat t]).toArray),
    ("file", fileJson (of text)), ("text", text),
    ("answer", listed ((log.usable.zip log.events).map fun (d, r) => s!"{d.data.value} {d.version} {r.event.table.name.tableName}"))]).compress

/-- A log as it could have been written by anybody: which of two sets, and who answers. -/
def showLog (written : List (String × String)) : String :=
  let entry : (Nat × String × String) → Recorded MayBeUsed := fun (i, id, owner) =>
    ⟨i + 1, (DataSetId.mk id).stream, ((written.take (i + 1)).filter (·.1 = id)).length, .given ⟨"ada"⟩ s!"{i}", "", ⟨0⟩,
      ⟨⟨owner, [file], layout⟩, ⟨⟨⟨id⟩, 1⟩, 1⟩, "a program"⟩⟩
  let log : Log MayBeUsed := ⟨⟨"first"⟩, (written.zipIdx.map fun ((id, owner), i) => entry (i, id, owner))⟩
  (Json.mkObj [("written", toJson (written.map fun (id, owner) => [id, owner])),
    ("answer", listed (log.usable.map fun d => s!"{d.data.value} {d.version}"))]).compress

/-- Every list of so many things. -/
def lists {A : Type} (all : List A) : Nat → List (List A)
  | 0 => [[]]
  | n + 1 => (lists all n).flatMap fun s => all.map (· :: s)

namespace TodoCases
def refusal : TodoRefusal → String
  | .emptyText => "empty text" | .textTooLong n => s!"text too long: {n}" | .alreadyExists => "already exists"
  | .notFound => "not found" | .cannotComplete => "cannot complete" | .cannotUncomplete => "cannot uncomplete"
  | .cannotDelete => "cannot delete"
def command : TodoCommand → List String
  | .create t => ["create", t] | .updateText t => ["updateText", t] | .complete => ["complete"]
  | .uncomplete => ["uncomplete"] | .delete => ["delete"] | .clear => ["clear"]
def event : TodoEvent → List String
  | .created t => ["created", t.value] | .textUpdated t => ["textUpdated", t.value] | .completed => ["completed"]
  | .uncompleted => ["uncompleted"] | .deleted => ["deleted"]
def state : Todo → List String
  | .absent => ["absent"] | .active t => ["active", t.value] | .completed t => ["completed", t.value] | .deleted => ["deleted"]

/-- A list of commands on one entry, each decided on what came before. -/
def decided (commands : List TodoCommand) : String := Id.run do
  let mut now := Todo.absent
  let mut answers : List Json := []
  for c in commands do
    match Todo.decide c now with
    | .ok es => answers := answers ++ [Json.mkObj [("wrote", toJson (es.map event))]]; now := es.foldl Todo.evolve now
    | .error r => answers := answers ++ [Json.mkObj [("refused", refusal r)]]
  let shown := (todoItems [("a", now)]).map fun i => [i.text, if i.completed then "done" else "open"]
  return (Json.mkObj [("commands", toJson (commands.map command)), ("answers", Json.arr answers.toArray), ("state", toJson (state now)), ("shown", toJson shown)]).compress

/-- Events in any order, also such as nobody would write. -/
def evolved (events : List TodoEvent) : String :=
  (Json.mkObj [("events", toJson (events.map event)), ("state", toJson (state (events.foldl Todo.evolve .absent)))]).compress

def print : IO Unit := do
  let many (n : Nat) (c : Char) := String.ofList (List.replicate n c)
  for n in [1, 2, 3, 4] do
    for s in lists [.create "a", .updateText "b", .updateText " ", .complete, .uncomplete, .delete, .clear] n do IO.println (decided s)
  let longest := TodoText.longest
  let typed := ["", " ", " a ", "\u00a0\u2003 a b \u3000", "\u00a0", "\u200b", "\t\n", many longest 'ä', many (longest + 1) 'a',
    " " ++ many longest 'a' ++ "\n", many (longest + 1) 'ä']
  for t in typed do IO.println (decided [.create t, .updateText t])
  -- Where `create` refuses a text, there is no entry whose text `updateText` could refuse.
  for t in typed do IO.println (decided [.create "a", .updateText t])
  for n in [1, 2, 3, 4] do
    for s in lists [.created ⟨"a"⟩, .textUpdated ⟨"b"⟩, .completed, .uncompleted, .deleted] n do IO.println (evolved s)
end TodoCases

namespace SessionCases
def ada : UserId := ⟨"ada"⟩
def refusal : SessionRefusal → String
  | .alreadyActive => "already active" | .noActiveSession => "no active session" | .expired => "expired"
  | .invalidated => "invalidated" | .stillValid => "still valid"
def there : Account := ⟨"https://auth.example.org", "7f3a"⟩
def another : Account := ⟨"https://accounts.example.com", "7f3a"⟩
def command : SessionCommand → List String
  | .create u a t => ["create", u.val, a.issuer, a.subject, toString t.millis] | .refresh now t => ["refresh", toString now.millis, toString t.millis]
  | .invalidate => ["invalidate"] | .endedThere => ["endedThere"] | .expire now => ["expire", toString now.millis]
def event : SessionEvent → List String
  | .created u a t => ["created", u.val, a.issuer, a.subject, toString t.millis] | .refreshed t => ["refreshed", toString t.millis]
  | .invalidated => ["invalidated"] | .expired => ["expired"]
def state : Session → List String
  | .none => ["none"] | .active u a t => ["active", u.val, a.issuer, a.subject, toString t.millis] | .expired => ["expired"] | .invalidated => ["invalidated"]

def decided (commands : List SessionCommand) : String := Id.run do
  let mut now := Session.none
  let mut answers : List Json := []
  for c in commands do
    match Session.decide c now with
    | .ok es => answers := answers ++ [Json.mkObj [("wrote", toJson (es.map event))]]; now := es.foldl Session.evolve now
    | .error r => answers := answers ++ [Json.mkObj [("refused", refusal r)]]
  return (Json.mkObj [("commands", toJson (commands.map command)), ("answers", Json.arr answers.toArray), ("state", toJson (state now))]).compress

def evolved (events : List SessionEvent) : String :=
  (Json.mkObj [("events", toJson (events.map event)), ("state", toJson (state (events.foldl Session.evolve .none)))]).compress

/-- Without `expire`, which the Rust does not have yet. -/
def print : IO Unit := do
  for n in [1, 2, 3, 4] do
    for s in lists [.create ada there ⟨30⟩, .refresh ⟨29⟩ ⟨60⟩, .refresh ⟨30⟩ ⟨90⟩, .refresh ⟨3⟩ ⟨5⟩, .invalidate, .endedThere] n do IO.println (decided s)
  for n in [1, 2, 3, 4] do
    for s in lists [.created ada there ⟨30⟩, .created ada another ⟨40⟩, .refreshed ⟨60⟩, .invalidated, .expired] n do IO.println (evolved s)
end SessionCases

/-! People, rights, and the door: a kind, its facts, and the answer. "-" is none. -/
namespace DoorCases
def ada : UserId := ⟨"ada"⟩
def bob : UserId := ⟨"bob"⟩
def here : Trusted := ⟨"https://auth.example.org", "ironstar"⟩
def out (kind : String) (facts : List String) (answer : String) : IO Unit :=
  IO.println (Json.mkObj [("kind", kind), ("facts", toJson facts), ("answer", answer)]).compress
def maybe : Option String → String := (·.getD "-")
def yes (b : Bool) : String := if b then "yes" else "no"
def notTaken : NotTaken → String
  | .notAsked => "not asked" | .tooLate => "too late" | .otherIssuer => "other issuer" | .notForUs => "not for us"
  | .otherNonce => "other nonce" | .over => "over" | .noProof => "no proof"
def right : Right → String | .use => "use" | .giveRights => "giveRights"
def names (l : List String) : String := ",".intercalate l
def linkCommand : LinkCommand → String | .link p => "link " ++ p.val | .unlink p => "unlink " ++ p.val
def linkEvent : LinkEvent → String | .linked p => "linked " ++ p.val | .unlinked => "unlinked"
def linkRefusal : LinkRefusal → String | .someoneElses => "someone else's"
def rightCommand : RightCommand → String | .give p r _ => "give " ++ right r ++ " " ++ p.val | .take p r _ => "take " ++ right r ++ " " ++ p.val

def print : IO Unit := do
  for issuer in [here.issuer, here.issuer ++ "/", "https://accounts.example.com"] do
    for audience in [["ironstar"], [], ["another"], ["ironstar", "another"]] do for nonce in [some "n", some "m", none] do
      for expires in [2000, 2001] do for signedInAt in [none, some 999, some 1000, some 62000, some 62001] do for how in [[], ["pwd"], ["pwd", "mfa"]] do
        for proof in [false, true] do
          let asked : Asked := ⟨"s", "n", "v", ⟨1000⟩, "/", if proof then .prove ada (.given ada "c") else .enter⟩
          let token : Token := ⟨issuer, audience, "7f3a", nonce, ⟨expires⟩, signedInAt.map (⟨·⟩), how, none⟩
          out "token" [issuer, names audience, maybe nonce, toString expires, maybe (signedInAt.map toString), names how, yes proof]
            (match token.check here asked ⟨2000⟩ with | .ok a => a.issuer ++ " " ++ a.subject | .error e => notTaken e)
  for browser in ["s", "p", "x"] do for state in ["s", "p", "x"] do for now in [1000, 120999, 121000, 600999, 601000] do
    let kept : List Asked := [⟨"s", "n", "v", ⟨1000⟩, "/", .enter⟩, ⟨"p", "n", "v", ⟨1000⟩, "/", .prove ada (.given ada "c")⟩]
    let (rest, answer) := takeBack kept browser state ⟨now⟩
    out "back" [browser, state, toString now] (names (rest.map Asked.state) ++ " " ++ match answer with | .ok a => "taken " ++ a.state | .error e => notTaken e)
  for path in ["/todos", "/", "/charts/days?x=1#y", "", "todos", "//evil.example", "/\\evil.example", "https://evil.example", "/\tx", "/a\nb",
      "/a//b", "/ä", " /todos", "\\/evil.example"] do out "page" [path] (ownPage path)
  for owner in [none, some ada, some bob] do for link in [none, some ada, some bob] do
    out "came" [maybe (owner.map (·.val)), maybe (link.map (·.val))]
      (match whoCame owner link ⟨"new"⟩ with | .ok p => p.val | .error e => linkRefusal e)
    for purpose in [Purpose.enter, .link ada, .prove ada (.given ada "c")] do
      out "proved" [maybe (owner.map (·.val)), match purpose with | .enter => "enter" | .link _ => "link" | .prove .. => "prove"]
        (yes (purpose.proved owner).isSome)
      out "linkTo" [maybe (owner.map (·.val)), match purpose with | .enter => "enter" | .link _ => "link" | .prove .. => "prove"]
        (match purpose.linkTo owner with | .ok p => maybe (p.map (·.val)) | .error e => notTaken e)
  for rights in [[], [Right.use], [.giveRights], [.use, .giveRights]] do
    out "giver" [names (rights.map right)] (maybe ((Giver.of ada rights).map (·.person.val)))
  let giver : Giver := ⟨ada, [.giveRights], rfl⟩
  for n in [1, 2, 3, 4] do for commands in lists [.link ada, .link bob, .unlink ada, .unlink bob] n do
    let mut now := none; let mut answers : List String := []
    for c in commands do
      match decideLink c now with
      | .ok es => answers := answers ++ [names (es.map linkEvent)]; now := es.foldl evolveLink now
      | .error e => answers := answers ++ [linkRefusal e]
    out "links" (commands.map linkCommand) ("; ".intercalate (answers ++ [maybe (now.map (·.val))]))
  for whose in [ada, bob] do for n in [1, 2, 3, 4] do
   for commands in lists [.give whose .use giver, .give whose .giveRights giver, .take whose .use giver, .take whose .giveRights giver] n do
    let now := commands.foldl (fun now c => match rights.decider.decide c now with | .ok es => es.foldl evolveRights now | .error _ => now) []
    out "rights" (commands.map rightCommand) (names (now.map right))
  let a : Account := ⟨here.issuer, "7f3a"⟩; let b : Account := ⟨here.issuer, "91bc"⟩; let c : Account := ⟨"https://accounts.example.com", "7f3a"⟩
  for accounts in [[], [a], [b], [c], [b, a]] do for written in [[], [Right.use], [.giveRights]] do
    let held := held a accounts written
    out "held" [names (accounts.map (·.stream)), names (written.map right)] (names (held.map right))
    for now in [29, 30] do
      out "entry" [toString now, names (held.map right)] (match entry (.active ada a ⟨30⟩) ⟨now⟩ (fun _ => held) with
        | .signIn => "sign in" | .noRight _ => "no right" | .in_ .. => "in")
  for issuer in [here.issuer, c.issuer] do for audience in [["ironstar"], ["another"], ["ironstar", "another"]] do for subject in [none, some "7f3a", some "91bc"] do
    for session in [none, some "there", some "elsewhere"] do for nonce in [none, some "n"] do for saysSo in [true, false] do for there in [none, some "there"] do
      out "out" [issuer, names audience, maybe subject, maybe session, maybe nonce, yes saysSo, maybe there]
        (yes (SignedOut.ends ⟨issuer, audience, subject, session, nonce, saysSo⟩ here (.active ada a ⟨30⟩) there))
end DoorCases

/-! Keys: a kind, its facts, and the answer. A key is "name|rights|alone|ends", and its person is ada. -/
namespace KeyCases
open DoorCases (ada bob out maybe yes names)
def scope : Scope String → String | .all => "*" | .only l => names l
def refusal : KeyRefusal → String
  | .noName => "no name" | .mayNothing => "may nothing" | .endedBefore => "ended before" | .exists_ => "exists" | .noKey => "no key"
def body (name : String) (s : Scope String) (alone : Bool) (ends : Option Time) : String :=
  "|".intercalate [name, scope s, yes alone, maybe (ends.map (toString ·.millis))]
def command : KeyCommand String → String
  | .make _ name s alone ends now => "make|" ++ body name s alone ends ++ "|" ++ toString now.millis | .end_ => "end"
def event : KeyEvent String → String | .made _ name s alone ends => "made|" ++ body name s alone ends | .ended => "ended"
def state : Key String → String | .none => "-" | .made _ name s alone ends => body name s alone ends | .ended p => "ended " ++ p.val

def print : IO Unit := do
  let made (name : String) (s : Scope String) (alone : Bool) (ends : Option Time) := KeyCommand.make ada name s alone ends ⟨10⟩
  let makes := [made "painter" (.only ["read", "ask"]) false (some ⟨90⟩), made "mine" .all true none, made " " .all false none,
    made "" .all false none, made "idle" (.only []) false none, made "late" .all false (some ⟨10⟩), made "late" .all false (some ⟨11⟩)]
  for n in [1, 2, 3] do for commands in lists (makes ++ [.end_]) n do
    let mut now := Key.none; let mut answers : List String := []
    for c in commands do
      match Key.decide c now with
      | .ok es => answers := answers ++ [names (es.map event)]; now := es.foldl Key.evolve now
      | .error e => answers := answers ++ [refusal e]
    out "keys" (commands.map command) ("; ".intercalate (answers ++ [state now]))
  let painter : KeyEvent String := .made ada "painter" (.only ["read", "ask"]) false (some ⟨90⟩)
  let mine : KeyEvent String := .made ada "mine" .all true none
  for n in [0, 1, 2, 3] do for events in lists [painter, mine, .ended] n do
    let now := events.foldl Key.evolve .none
    out "evolved" (events.map event) (state now)
    for at_ in [89, 90, 91] do for has in [true, false] do for lost in [true, false] do
      out "principal" ([toString at_, yes has, yes lost] ++ events.map event) (match now.principal "h" ⟨at_⟩ (fun _ => ⟨has, lost⟩) with
        | some ⟨p, .key h s alone⟩ => "|".intercalate [p.val, h, scope s, yes alone]
        | _ => "-")
  let c : CommandId := .given ada "c"; let d : CommandId := .given ada "d"
  let ways : List (String × Way String) := [("page", .page none), ("page c", .page (some c)), ("page d", .page (some d)), ("*", .key "h" .all true),
    ("read,ask", .key "h" (.only ["read", "ask"]) false), ("old", .key "h" (.only ["old"]) false)]
  let needs : List (String × Needs String) := [("read", .right "read"), ("answer", .right "answer"), ("page", .page), ("proof", .proof),
    ("end ada", .endKey ada), ("end bob", .endKey bob), ("make", (made "painter" .all false none).needs ada),
    ("end", (KeyCommand.end_ : KeyCommand String).needs ada), ("end his", (KeyCommand.end_ : KeyCommand String).needs bob)]
  for (w, way) in ways do for (n, need) in needs do out "may" [w, n] (yes (Principal.may ⟨ada, way⟩ c need))
  -- What a key has: every list of up to two declared rights, also one right twice, and one of three. `old` is never declared.
  let ticks : List (String × Tick) := [("set", .set), ("unset", .unset), ("own", .ownOnly)]
  let pairs := ["read", "ask", "hear"].flatMap fun r => ticks.map fun (word, tick) => (r ++ "=" ++ word, r, tick)
  let three := [("read=set", "read", .set), ("ask=unset", "ask", .unset), ("hear=own", "hear", .ownOnly)]
  for declared in [0, 1, 2].flatMap (lists pairs) ++ [three] do
    for s in [.all, .only ["read", "ask"], .only ["hear"], .only ["old"], .only []] do
      let has := s.whatItHas (declared.map (·.2))
      out "has" (scope s :: declared.map (·.1)) ("|".intercalate (scope has :: ["read", "ask", "hear", "old"].map (yes <| has.has ·)))
end KeyCases

namespace WorkspaceCases
abbrev Line := List String

/-- How one kind of stream is written. A state is a list of lines, and none says that
there is nothing. -/
structure Said (Command State Event Refusal : Type) where
  command : Command → Line
  event : Event → Line
  refusal : Refusal → String
  state : State → List Line

variable {Command State Event Refusal : Type}

def decided (area : Area Command State Event Refusal) (said : Said Command State Event Refusal) (commands : List Command) : String := Id.run do
  let mut now := area.decider.initial
  let mut answers : List Json := []
  for c in commands do
    match area.decider.decide c now with
    | .ok es => answers := answers ++ [Json.mkObj [("wrote", toJson (es.map said.event))]]; now := es.foldl area.decider.evolve now
    | .error r => answers := answers ++ [Json.mkObj [("refused", said.refusal r)]]
  return (Json.mkObj [("kind", area.kind), ("commands", toJson (commands.map said.command)), ("answers", Json.arr answers.toArray),
    ("state", toJson (said.state now))]).compress

def evolved (area : Area Command State Event Refusal) (said : Said Command State Event Refusal) (events : List Event) : String :=
  (Json.mkObj [("kind", area.kind), ("events", toJson (events.map said.event)),
    ("state", toJson (said.state (area.decider.replay events)))]).compress

/-- Every list of up to `n` commands and of up to `n` events, each also after a `first`. -/
def printArea (area : Area Command State Event Refusal) (said : Said Command State Event Refusal) (n : Nat)
    (first : Command) (commands : List Command) (begun : Event) (events : List Event) : IO Unit := do
  for k in List.range (n + 1) do
    for s in lists commands k do
      IO.println (decided area said (first :: s))
      if k < n then IO.println (decided area said s)
    for s in lists events k do
      IO.println (evolved area said (begun :: s))
      if k < n then IO.println (evolved area said s)

def visibility : Visibility → String
  | .public => "public" | .private => "private"
def theme : Theme → String
  | .light => "light" | .dark => "dark" | .system => "system"
def preferencesRefusal : PreferencesRefusal → String
  | .notInitialized => "NotInitialized"
def placement (p : Placement) : Line :=
  [p.chart, p.definition, toString p.position.1, toString p.position.2, toString p.size.1, toString p.size.2] ++ p.tab.toList

def workspace : Said WorkspaceCommand Workspace WorkspaceEvent WorkspaceRefusal where
  command
    | .create n o v => ["create", n, o.val, visibility v] | .rename n => ["rename", n] | .setVisibility v => ["setVisibility", visibility v]
  event
    | .created n o v => ["created", n, o.val, visibility v] | .renamed a b => ["renamed", a, b]
    | .visibilityChanged a b => ["visibilityChanged", visibility a, visibility b]
  refusal
    | .alreadyExists => "AlreadyExists" | .notFound => "NotFound" | .invalidName => "InvalidName"
  state
    | .absent => [] | .active n o v => [[n, o.val, visibility v]]

def workspacePreferences : Said WorkspacePreferencesCommand WorkspacePreferences WorkspacePreferencesEvent PreferencesRefusal where
  command
    | .initialize => ["initialize"] | .setDefaultCatalog c => ["setDefaultCatalog", c] | .clearDefaultCatalog => ["clearDefaultCatalog"]
    | .updateLayoutDefaults l => ["updateLayoutDefaults", l]
  event
    | .initialized => ["initialized"] | .defaultCatalogSet c => ["defaultCatalogSet", c] | .defaultCatalogCleared => ["defaultCatalogCleared"]
    | .layoutDefaultsUpdated l => ["layoutDefaultsUpdated", l]
  refusal := preferencesRefusal
  state
    | .none => [] | .set c l => [c.toList, [l]]

def dashboard : Said DashboardCommand Dashboard DashboardEvent DashboardRefusal where
  command
    | .create w n => ["create", w, n] | .rename n => ["rename", n] | .addChart p => "addChart" :: placement p
    | .removeChart c => ["removeChart", c] | .addTab t => ["addTab", t.id, t.name] | .removeTab t => ["removeTab", t]
    | .moveChartToTab c t => ["moveChartToTab", c, t]
  event
    | .created w n => ["created", w, n] | .renamed n => ["renamed", n] | .chartAdded p => "chartAdded" :: placement p
    | .chartRemoved c => ["chartRemoved", c] | .tabAdded t => ["tabAdded", t.id, t.name] | .tabRemoved t => ["tabRemoved", t]
    | .chartMovedToTab c t => ["chartMovedToTab", c, t]
  refusal
    | .alreadyExists => "AlreadyExists" | .notFound => "NotFound" | .chartNotFound => "ChartNotFound" | .tabNotFound => "TabNotFound"
  state
    | .absent => []
    | .shown b => [[b.workspace, b.name]] ++ b.charts.map ("chart" :: placement ·) ++ b.tabs.map fun t => ["tab", t.id, t.name]

def savedQuery : Said SavedQueryCommand SavedQuery SavedQueryEvent SavedQueryRefusal where
  command
    | .save w n s d => ["save", w, n, s, d] | .delete => ["delete"] | .rename n => ["rename", n] | .updateSql s => ["updateSql", s]
    | .updateDataset d => ["updateDataset", d]
  event
    | .saved w n s d => ["saved", w, n, s, d] | .deleted => ["deleted"] | .renamed n => ["renamed", n] | .sqlUpdated s => ["sqlUpdated", s]
    | .datasetUpdated d => ["datasetUpdated", d]
  refusal
    | .alreadyExists => "AlreadyExists" | .notFound => "NotFound"
  state
    | .absent => [] | .kept w n s d => [[w, n, s, d]]

def userPreferences : Said UserPreferencesCommand UserPreferences UserPreferencesEvent PreferencesRefusal where
  command
    | .initialize => ["initialize"] | .setTheme t => ["setTheme", theme t] | .setLocale l => ["setLocale", l]
    | .updateUiState s => ["updateUiState", s]
  event
    | .initialized => ["initialized"] | .themeSet t => ["themeSet", theme t] | .localeSet l => ["localeSet", l]
    | .uiStateUpdated s => ["uiStateUpdated", s]
  refusal := preferencesRefusal
  state
    | .none => [] | .set t l u => [[theme t, l, u]]

def print : IO Unit := do
  let (ada, bob) : UserId × UserId := (⟨"ada"⟩, ⟨"bob"⟩)
  printArea workspaces workspace 2 (.create " Blue " ada .private)
    [.create "Green" bob .public, .rename "Blue", .rename " Green\n", .rename " ", .setVisibility .public, .setVisibility .private]
    (.created "Blue" ada .private)
    [.created "Green" bob .public, .renamed "Blue" "Green", .visibilityChanged .private .public, .visibilityChanged .public .private]
  printArea Ironstar.workspacePreferences workspacePreferences 2 .initialize
    [.initialize, .setDefaultCatalog "ducklake:a", .setDefaultCatalog "ducklake:b", .clearDefaultCatalog, .updateLayoutDefaults "{\"a\":1}", .updateLayoutDefaults "{}"]
    .initialized
    [.initialized, .defaultCatalogSet "ducklake:a", .defaultCatalogSet "ducklake:b", .defaultCatalogCleared, .layoutDefaultsUpdated "{\"a\":1}"]
  let (c1, c2) : Placement × Placement := (⟨"c1", "numbers", (0, 1), (6, 4), none⟩, ⟨"c2", "phase", (2, 3), (5, 7), some "t1"⟩)
  printArea dashboards dashboard 2 (.create "w" "Numbers")
    [.create "x" "Other", .rename "Years", .rename "Numbers", .addChart c1, .addChart { c1 with definition := "other" }, .addChart c2, .removeChart "c1",
     .addTab ⟨"t1", "One"⟩, .addTab ⟨"t2", "Two"⟩, .removeTab "t1", .moveChartToTab "c1" "t1", .moveChartToTab "c2" "t2"]
    (.created "w" "Numbers")
    [.created "x" "Other", .renamed "Years", .chartAdded c1, .chartAdded c2, .chartRemoved "c1", .tabAdded ⟨"t1", "One"⟩, .tabRemoved "t1",
     .tabRemoved "t2", .chartMovedToTab "c1" "t1", .chartMovedToTab "c2" "t2"]
  for s in lists [.addChart c1, .addChart c2, .addTab ⟨"t1", "One"⟩, .removeTab "t1", .moveChartToTab "c1" "t1"] 4 do
    IO.println (decided dashboards dashboard (.create "w" "Numbers" :: s))
  printArea savedQueries savedQuery 2 (.save "w" "All" "select 1" "hf://a")
    [.save "x" "Other" "select 2" "hf://b", .delete, .rename "All", .rename "Some", .updateSql "select 2", .updateDataset "hf://b"]
    (.saved "w" "All" "select 1" "hf://a")
    [.saved "x" "Other" "select 2" "hf://b", .deleted, .renamed "Some", .sqlUpdated "select 2", .datasetUpdated "hf://b"]
  printArea Ironstar.userPreferences userPreferences 2 .initialize
    [.initialize, .setTheme .dark, .setTheme .light, .setTheme .system, .setLocale "de-DE", .setLocale "en-US", .updateUiState "{\"a\":1}"]
    .initialized [.initialized, .themeSet .dark, .themeSet .light, .localeSet "de-DE", .uiStateUpdated "{\"a\":1}"]

def names : IO Unit := do
  let many (n : Nat) (c : Char) := String.ofList (List.replicate n c)
  for (kind, longest) in [("workspace", workspaceNameLongest), ("dashboard", dashboardNameLongest), ("tab", tabNameLongest),
      ("query", queryNameLongest), ("locale", localeLongest)] do
    for t in ["", " \u00a0", "\u2003 a b\n", many longest 'ä', many (longest + 1) 'a', " " ++ many longest 'a' ++ " "] do
      IO.println (Json.mkObj [("kind", kind), ("typed", t), ("text", toJson (shortText longest t))]).compress
end WorkspaceCases

namespace AnalyticsCases
open WorkspaceCases (Said printArea decided evolved)

def catalog : Said CatalogCommand Catalog CatalogEvent CatalogRefusal where
  command
    | .select u => ["select", u] | .refresh d => "refresh" :: info d
  event
    | .selected u => ["selected", u] | .refreshed d => "refreshed" :: info d
  refusal
    | .noneSelected => "NoCatalogSelected"
  state
    | .none => [] | .active u d => [u :: info d]
where info (d : List DatasetInfo) : List String := d.flatMap fun i => [i.name, toString i.tables, i.schemaVersion]

def question (q : Question) : List String := [q.id, q.sql] ++ q.dataset.toList

def query : Said QueryCommand QuerySession QueryEvent QueryRefusal where
  command
    | .start q => "start" :: question q | .begin i => ["begin", i] | .complete i r m => ["complete", i, toString r, toString m]
    | .fail i e => ["fail", i, e] | .cancel i r => ["cancel", i] ++ r.toList
  event
    | .started q => "started" :: question q | .began i => ["began", i] | .completed i r m => ["completed", i, toString r, toString m]
    | .failed i e => ["failed", i, e] | .canceled i r => ["canceled", i] ++ r.toList
  refusal
    | .alreadyInProgress => "QueryAlreadyInProgress" | .noneInProgress => "NoQueryInProgress" | .otherQuery => "QueryIdMismatch"
    | .ended => "TerminalState" | .notNow => "InvalidTransition"
  state s := [status s.status, [toString s.answered]]
where status : QueryStatus → List String
  | .idle => ["idle"] | .pending q => "pending" :: question q | .executing q => "executing" :: question q
  | .completed i r m => ["completed", i, toString r, toString m] | .failed i e => ["failed", i, e] | .canceled i r => ["canceled", i] ++ r.toList

def print : IO Unit := do
  let numbers : DatasetInfo := ⟨"numbers", 1, "2"⟩
  printArea catalogs catalog 3 (.select "ducklake:a") [.select "ducklake:a", .select "ducklake:b", .refresh [numbers], .refresh []]
    (.selected "ducklake:a") [.selected "ducklake:b", .refreshed [numbers], .refreshed []]
  let (q1, q2) : Question × Question := (⟨"q1", "select 1", some "hf://a"⟩, ⟨"q2", "select 2", none⟩)
  printArea querySessions query 2 (.start q1)
    [.start q2, .begin "q1", .begin "q2", .complete "q1" 21 8, .complete "q2" 3 4, .fail "q1" "no such column", .cancel "q1" none, .cancel "q1" (some "too slow")]
    (.started q1)
    [.started q2, .began "q1", .began "q2", .completed "q1" 21 8, .completed "q2" 3 4, .failed "q1" "no such column", .canceled "q1" none,
     .canceled "q2" (some "too slow")]
  for s in lists [.begin "q1", .complete "q1" 21 8, .cancel "q1" none, .start q2, .begin "q2"] 4 do IO.println (decided querySessions query (.start q1 :: s))
  for s in lists [.began "q1", .completed "q1" 21 8, .started q2, .canceled "q2" none] 4 do IO.println (evolved querySessions query (.started q1 :: s))

/-- What a page that follows the queries shows of those that have ended. -/
def history : IO Unit := do
  let (q1, q2) : Question × Question := (⟨"q1", "select 1", some "hf://a"⟩, ⟨"q2", "select 2", none⟩)
  for tail in lists [.began "q2", .completed "q2" 3 4, .failed "q2" "no", .canceled "q2" none, .canceled "q1" none, .completed "q1" 21 8] 2 do
    for middle in [[], [.began "q1", .completed "q1" 21 8], [.canceled "q1" none]] do
      let events : List QueryEvent := .started q1 :: middle ++ .started q2 :: tail
      let ended := (queryHistory.replay events).2
      IO.println (Json.mkObj [("kind", "history"), ("events", toJson (events.map query.event)),
        ("state", toJson (ended.map fun e => question e.question ++ query.status e.ending))]).compress
end AnalyticsCases

/-! A run: commands on one run, each decided on what came before; and what the workflow does,
whatever happens to it. -/
namespace RunCases

abbrev Command := RunCommand (Analysis String) String String
def years (v : Version) : Analysis String := ⟨⟨⟨"years"⟩, v⟩, "compute"⟩
def outcome : Outcome String String → String
  | .finished t => "finished " ++ t | .failed f => "failed " ++ f | .canceled => "canceled"
def command : Command → String
  | .request i => s!"request {i.data.version}" | .start => "start" | .askCancel => "cancel" | .finish o => outcome o
def event : RunEvent (Analysis String) String String → String
  | .requested i => s!"requested {i.data.version}" | .started => "started" | .cancelAsked => "cancelAsked"
  | .ended o => "ended " ++ outcome o
def refusal : RunRefusal → String
  | .dataNotUsable d => "dataNotUsable " ++ listed (d.map fun x => s!"{x.data.value} {x.version}")
  | .noSuchRun => "noSuchRun" | .existsAlready => "existsAlready" | .notStarted => "notStarted"
  | .hasEnded => "hasEnded" | .notAskedToCancel => "notAskedToCancel"
def state {Input : Type} : Run Input String String → String
  | .absent => "absent" | .waiting _ a => s!"waiting {a}" | .running _ a => s!"running {a}" | .ended o => "ended " ++ outcome o

def decided (commands : List Command) : String := Id.run do
  let mut now : Run (Analysis String) String String := .absent
  let mut answers : List String := []
  for c in commands do
    match Run.decide [⟨⟨"years"⟩, 1⟩] c now with
    | .ok es => answers := answers ++ [listed (es.map event)]; now := es.foldl Run.evolve now
    | .error r => answers := answers ++ [refusal r]
  return (Json.mkObj [("commands", toJson (commands.map command)), ("answers", toJson answers), ("state", state now),
    ("goesOn", now.goesOn)]).compress

def evolved (events : List (RunEvent (Analysis String) String String)) : String :=
  (Json.mkObj [("events", toJson (events.map event)), ("state", state (events.foldl Run.evolve .absent))]).compress

/-- The plan that `TriedRun` tries, with an analysis for its input. -/
def plan : Plan (Analysis String) Nat Nat String String :=
  { retries := 2, again := (· != "hopeless"), timeout := "slow"
    check := fun _ rows => if rows = 0 then .error "empty" else .ok rows
    conclude := fun _ table => s!"{table}" }
def happens : Happens Nat String → String
  | .carried (.made n) => s!"made {n}" | .carried (.failed f) => "failed " ++ f | .carried .timedOut => "timedOut"
  | .cancelAsked => "cancel"
def step : Step (Analysis String) String String → String
  | .start => "start" | .work _ n => s!"work {n}" | .finish o => "finish " ++ outcome o | .done => "done"

def carried (all : List (Happens Nat String)) : String := Id.run do
  let mut now := (Run.waiting (years 1) false, Carried.fresh)
  let mut steps : List String := []
  for h in all do
    steps := steps ++ [step (plan.next now.2 now.1)]
    now := plan.happen now h
  return (Json.mkObj [("happens", toJson (all.map happens)), ("steps", toJson steps), ("state", state now.1),
    ("tried", toJson now.2.tried)]).compress

/-- A run in any state, and then its workflow is given up. -/
def brokenOff (events : List (RunEvent (Analysis String) String String)) : String :=
  let run := events.foldl Run.evolve .absent
  let next := run.breakOff "too often"
  (Json.mkObj [("before", toJson (events.map event)), ("steps", toJson [step (run.brokenOff "too often"), step (next.brokenOff "too often")]),
    ("state", state (next.breakOff "too often"))]).compress

def print : IO Unit := do
  for n in [0, 1, 2, 3, 4] do
    for es in lists [.requested (years 1), .started, .cancelAsked, .ended (.finished "7")] n do IO.println (brokenOff es)
  for n in [1, 2, 3, 4] do
    for cs in lists [.request (years 1), .start, .askCancel, .finish (.finished "7"), .finish (.failed "bad"), .finish .canceled] n do
      IO.println (decided cs)
    for es in lists [.requested (years 1), .started, .cancelAsked, .ended (.finished "7"), .ended .canceled] n do IO.println (evolved es)
  IO.println (decided [.request (years 2), .request (years 1), .request (years 2)])
  for n in [1, 2, 3, 4, 5] do
    for hs in lists [.carried (.made 7), .carried (.made 0), .carried (.failed "hopeless"), .carried .timedOut, .cancelAsked] n do
      IO.println (carried hs)

end RunCases

namespace IngestionCases
open TriedIngestion

def words : Does → String
  | .request id data owner program => s!"request {id} {data.replace " " "_"} {owner} {program}"
  | .start id => s!"start {id}" | .cancel id => s!"cancel {id}" | .fail id => s!"fail {id}"
  | .finish id v => s!"finish {id} {v}" | .bring id owner v => s!"bring {id} {owner} {v}" | .allow owner v => s!"allow {owner} {v}"
def refusal : IngestionRefusal → String
  | .another id => s!"another {id.value}" | .otherVersion => "otherVersion" | .run why => RunCases.refusal why
def state : Ingestion → String
  | .absent => "absent" | .waiting _ stop => s!"waiting {stop}" | .running _ stop => s!"running {stop}"
  | .ended (.finished v) => s!"finished {v.version}" | .ended (.failed _) => "failed" | .ended .canceled => "canceled"

/-- What is said to each, and what the log says in the end. The set of `allowed` stands for the real
one, whose checksum the Rust computes. -/
def played (all : List Does) : String := Id.run do
  let mut books := Books.empty
  let mut answers : List String := []
  for what in all do
    let next := does books what
    answers := answers ++ [match command what with
      | some (id, command) => match Ingestion.decide books command (books.request id) with
        | .error why => refusal why
        | .ok _ => if next = books then "nothing" else "saved"
      | none => if next = books then "nothing" else "saved"]
    books := next
  return (Json.mkObj [("does", toJson (all.map words)), ("answers", toJson answers),
    ("states", toJson (["r1", "r2"].map fun id => state (books.request ⟨id⟩))),
    ("versions", toJson (books.versions.map fun v => s!"{v.name.version} {v.entry.description.owner}")),
    ("settled", toJson (["P1", "P2"].map fun p => ((books.settled daysId p).map (·.version)).getD 0))]).compress

def print : IO Unit := do
  let first : Does := .request "r1" "days" "ada" "P1"
  let second : Does := .request "r2" "days" "bob" "P2"
  let all : List Does := [first, second, .request "r2" "other days" "ada" "P2", .start "r1", .start "r2", .cancel "r1",
    .fail "r1", .finish "r1" 1, .finish "r1" 2, .bring "r1" "ada" 1, .bring "r1" "ada" 2, .bring "r1" "bob" 1,
    .bring "r2" "bob" 1, .bring "r2" "bob" 2, .allow "ada" 1, .allow "bob" 1, .allow "bob" 2]
  for n in [1, 2] do for s in lists all n do IO.println (played s)
  -- From where most of them can be done.
  for before in [[first, .start "r1"], [first, .start "r1", .bring "r1" "ada" 1, second, .start "r2"], [.allow "ada" 1, first, .start "r1"]] do
    for n in [1, 2] do for s in lists all n do IO.println (played (before ++ s))
end IngestionCases

namespace SentCases

/-- A command as it comes in: who sends it, under which id, with which checksum of the request,
for which kind of stream, and what the rules make of it. An empty name stands for nobody: the Rust
then runs without signing in. -/
structure Sending where
  person : String
  id : String
  request : String
  kind : String
  does : String
  deriving DecidableEq

/-- The rules write as many events as the command says, do nothing, or refuse. -/
def rules (kind : String) : Area Nat Unit Nat Unit where
  kind
  decider := ⟨fun n _ => if n = 9 then .error () else .ok (List.replicate n 1), fun _ _ => (), ()⟩
  giver _ := .person

instance : IsFinal Nat := ⟨fun _ => false⟩

/-- Each command names a new stream, as one that begins something does. -/
def played (sendings : List Sending) : String := Id.run do
  let mut log : Log Nat := ⟨⟨"first"⟩, []⟩
  let mut answers : List String := []
  for (s, n) in sendings.zipIdx do
    let id : CommandId := .given ⟨s.person⟩ s.id
    let command := match s.does with | "write 1" => 1 | "write 2" => 2 | "nothing" => 0 | _ => 9
    match log.before s.kind ⟨id, s.request⟩ with
    | .same stream events => answers := answers ++ [s!"before {stream.id} {events.length}"]
    | .another => answers := answers ++ ["another"]
    | .never =>
      let (next, answer) := (rules s.kind).give log s!"s{n}" id command ⟨n⟩ s.request
      log := next
      answers := answers ++ [match answer with
        | .wrote events => s!"wrote {events.length}" | .nothingToDo => "nothing" | .refused _ => "refused"
        | .known => "known" | .another => "another" | .notYours => "not yours" | .notSaved => "not saved"]
  return (Json.mkObj [("sendings", toJson (sendings.map fun s => [s.person, s.id, s.request, s.kind, s.does])),
    ("answers", toJson answers)]).compress

def print : IO Unit := do
  let all : List Sending := [⟨"ada", "k", "q", "Seat", "write 1"⟩, ⟨"ada", "k", "r", "Seat", "write 1"⟩,
    ⟨"ada", "k", "q", "Table", "write 1"⟩, ⟨"", "k", "q", "Seat", "write 1"⟩, ⟨"bob", "k", "q", "Seat", "write 2"⟩,
    ⟨"ada", "l", "q", "Seat", "write 2"⟩, ⟨"ada", "k", "q", "Seat", "refuse"⟩, ⟨"ada", "k", "q", "Seat", "nothing"⟩]
  for n in [1, 2, 3] do for s in lists all n do IO.println (played s)
end SentCases

def main (args : List String) : IO UInt32 := do
  if args = ["sent"] then SentCases.print; return 0
  if args = ["ingestion"] then IngestionCases.print; return 0
  if args = ["run"] then RunCases.print; return 0
  if args = ["todo"] then TodoCases.print; return 0
  if args = ["key"] then KeyCases.print; return 0
  if args = ["door"] then DoorCases.print; return 0
  if args = ["session"] then SessionCases.print; return 0
  if args = ["workspace"] then WorkspaceCases.print; return 0
  if args = ["analytics"] then AnalyticsCases.print; AnalyticsCases.history; return 0
  if args = ["name"] then WorkspaceCases.names; return 0
  for n in [1, 2, 3] do
    for allowed in lists [("ada", 1), ("bob", 1), ("ada", 2), ("bob", 3), ("", 1)] n do IO.println (showAllowed allowed)
    for written in lists [("a", "ada"), ("a", ""), ("b", "bob")] n do IO.println (showLog written)
  -- every combination of facts, for one file and for two
  let given := of text
  let files : List SourceFile :=
    ["here", "", " \t"].flatMap fun origin =>
    [given.checksum, "", "66d3", String.ofList (List.replicate 64 'g')].flatMap fun checksum =>
    [none, some .noneStated, some (.stated "CC0"), some (.stated " ")].flatMap fun license =>
    [none, some ⟨2026, 12, 24⟩, some ⟨2026, 2, 29⟩, some ⟨2024, 2, 29⟩].map fun downloaded =>
      ⟨origin, checksum, license, downloaded⟩
  for f in files do for owner in ["a", ""] do IO.println (show_ owner [f] [text])
  for f in files.take 40 do IO.println (show_ "a" [given, f] [text, text])
  for (fs, ts) in [([], []), ([], [text]), ([given], []), ([given], [text, text]), ([given], [text ++ " "]), ([given, given], [text, text])] do
    IO.println (show_ "a" fs ts)
  for y in [0, 1, 1900, 2000, 2023, 2024] do for m in [0, 1, 2, 4, 12, 13] do for d in [0, 1, 28, 29, 30, 31, 32] do
    IO.println (show_ "a" [{ given with downloaded := some ⟨y, m, d⟩ }] [text])
  -- what can stand in one place
  for new in ["200", "0", "00200", "200.", "200.5", "-200", "+200", "1e3", "NaN", "many", "?", "", " ", "200,5", "20 0", "٣", "4294967295"] do
    let t := text.replace "200" new
    IO.println (show_ "a" [of t] [t])
  -- what can be wrong with the whole
  for (old, new) in [("2, 200", "1, 200"), ("2, 200", "3, 200"), ("2, 200", "4, 200"), ("2, 200", "x, 200"), ("2, 200", ", 200"), ("2, 200", "2 0, 200"),
      ("2, 200", "02, 200"), ("2, 200", "2, 200, 1"), ("2, 200", "2"), ("2, 200\n", ""), ("1, 100", "0, 100"), ("count", "counts"), ("day", "Day"), ("count", ""),
      ("day, count\n", ""), ("day, count", "count,day"), ("day, count", "day, count, count"), ("# a remark", " # a remark"),
      ("300", "300\n3, 1\n2, 1"), ("300", "300\n50, 1"), ("300", "300\n50, 1\n0, 1"), ("\n", "\r\n"), ("\n", " \n"), ("\n", "\n\n"), ("\n", "\n#\n")] do
    let t := text.replace old new
    IO.println (show_ "a" [of t] [t])
  -- columns
  let day : Column := layout.columns.headD ⟨"day", .wholeNumber, none, ""⟩
  for unit in [none, some .none, some (.unit "t"), some (.unit " ")] do for meaning in ["m", ""] do for kind in [Kind.text, .decimal] do
    for key in [["day"], [], ["month"], ["day", "day"], ["day", "month"]] do
      IO.println (showLayout ⟨1, [{ day with unit, meaning, kind }], key⟩)
  IO.println (showLayout ⟨2, [], ["day"]⟩); IO.println (showLayout layout)
  -- the release that codes come from
  let sum := file.checksum
  for kind in [Kind.count, .estimate] do IO.println (showLayout ⟨1, [{ day with unit := some .none, meaning := "m", kind }], ["day"]⟩)
  for ontology in ["Anatomy", " "] do for name in ["2026-11-05", ""] do for checksum in [sum, "", "66d3"] do for meaning in ["m", ""] do
    IO.println (showLayout ⟨1, [{ day with unit := some .none, meaning, kind := .code ⟨ontology, name, checksum⟩ }], ["day"]⟩)
  return 0
