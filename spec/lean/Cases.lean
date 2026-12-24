import Ironstar
import Lean.Data.Json
open Ironstar Pelts Lean

/-! `cases data` prints data sets with the answer of `Shape.accept` for each, one JSON object in a
line, and `cases todo` and `cases session` lists of commands and events with what comes
of them. The Rust
is given the same and must answer the same. With the paths of the two real
files it tries those instead and prints the answers only. -/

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

def cell : Cell Why ThousandPelts → String
  | .value v => s!"{v.pelts}"
  | .missing .notRecorded => "notRecorded"
  | .missing .illegible => "illegible"

def fact : Lacking → String
  | .owner => "owner" | .anyFile => "any file" | .anyColumn => "any column" | .key => "key"
  | .origin i => s!"origin of file {i}" | .checksum i => s!"checksum of file {i}"
  | .licence i => s!"licence of file {i}" | .downloaded i => s!"download day of file {i}"
  | .unit c => s!"unit of {c}" | .meaning c => s!"meaning of {c}"

def listed (items : List String) : String := ", ".intercalate items

def answer {shape : Shape PeltYear Nat} : Except (Refused Nat) (DataSet shape) → String
  | .ok set => "accepted: " ++ listed (set.rows.map fun r => s!"{r.year} {cell r.hare} {cell r.lynx}")
  | .error (.lacking facts) => "not known: " ++ listed (facts.map fact)
  | .error .otherFiles => "not the files that were described"
  | .error (.unreadable (.noColumn name)) => s!"cannot be read, no column {name}"
  | .error (.unreadable (.cell line text)) => s!"cannot be read, line {line}: {text}"
  | .error (.twice keys) => "there twice: " ++ listed (keys.map toString)
  | .error (.leftOut keys) => "left out: " ++ listed (keys.map toString)
  | .error (.notExpected keys) => "not expected: " ++ listed (keys.map toString)

def dayJson (d : Day) : Json := Json.mkObj [("year", d.year), ("month", d.month), ("day", d.day)]
def fileJson (f : SourceFile) : Json := Json.mkObj
  [("origin", f.origin), ("checksum", f.checksum),
   ("licence", match f.licence with
    | none => Json.null | some .noneStated => "noneStated" | some (.stated t) => Json.mkObj [("stated", t)]),
   ("downloaded", (f.downloaded.map dayJson).getD Json.null)]
def columnJson (c : Column) : Json := Json.mkObj
  [("name", c.name), ("meaning", c.meaning),
   ("kind", match c.kind with | .wholeNumber => "wholeNumber" | .decimal => "decimal" | .text => "text"),
   ("unit", match c.unit with
    | none => Json.null | some .none => "none" | some (.unit u) => Json.mkObj [("unit", u)])]
def filesJson (files : List SourceFile) : Json := Json.arr (files.map fileJson).toArray

def show_ (owner : String) (files : List SourceFile) (texts : List String) (named marked : Bool) : String :=
  let marks := if marked then [("", Why.notRecorded), ("?", Why.illegible)] else []
  let shape := Pelts.shape 1901 1903 (if named then readNamed marks else readSpaced marks)
  (Json.mkObj [("owner", owner), ("files", filesJson files), ("texts", Json.arr (texts.map Json.str).toArray),
    ("named", named), ("marked", marked), ("answer", answer (shape.accept Sha256.digest owner files texts))]).compress

def showLayout (l : Layout) : String :=
  (Json.mkObj [("layout", Json.mkObj [("columns", Json.arr (l.columns.map columnJson).toArray), ("key", toJson l.key)]),
    ("answer", listed ((Description.mk "a" [years21File] l).lacks.map fact))]).compress

def good : String := "# a remark\nYear, Lynx, Hare\n1901, 6.1, 47.2\n1902, 9.8, 70.2\n1903, 35.2, 77.4\n"
def spaced : String := "1901 47.2 6.1 \n\n1902 70.2  9.8\r\n1903 77.4 35.2"
def of (text : String) : SourceFile := { years21File with checksum := Sha256.digest text }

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
  | .uncomplete => ["uncomplete"] | .delete => ["delete"]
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
    for s in lists [.create "a", .updateText "b", .updateText " ", .complete, .uncomplete, .delete] n do IO.println (decided s)
  for t in ["", " ", " a ", "\u00a0\u2003 a b \u3000", "\u00a0", "\u200b", "\t\n", many 500 'ä', many 501 'a', " " ++ many 500 'a' ++ "\n", many 501 'ä'] do
    IO.println (decided [.create t, .updateText t])
  for n in [1, 2, 3, 4] do
    for s in lists [.created ⟨"a"⟩, .textUpdated ⟨"b"⟩, .completed, .uncompleted, .deleted] n do IO.println (evolved s)
end TodoCases

namespace SessionCases
def ada : UserId := ⟨"ada"⟩
def from_ : SessionMetadata := ⟨some "192.0.2.1", none⟩
def refusal : SessionRefusal → String
  | .alreadyActive => "already active" | .noActiveSession => "no active session" | .expired => "expired"
  | .invalidated => "invalidated" | .stillValid => "still valid"
def provider : Provider → String
  | .gitHub => "github" | .google => "google"
def command : SessionCommand → List String
  | .create u p t _ => ["create", u.val, provider p, toString t.millis] | .refresh t => ["refresh", toString t.millis]
  | .invalidate => ["invalidate"] | .expire now => ["expire", toString now.millis]
def event : SessionEvent → List String
  | .created u p t _ => ["created", u.val, provider p, toString t.millis] | .refreshed t => ["refreshed", toString t.millis]
  | .invalidated => ["invalidated"] | .expired => ["expired"]
def state : Session → List String
  | .none => ["none"] | .active u t => ["active", u.val, toString t.millis] | .expired => ["expired"] | .invalidated => ["invalidated"]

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
    for s in lists [.create ada .gitHub ⟨30⟩ from_, .refresh ⟨60⟩, .refresh ⟨5⟩, .invalidate] n do IO.println (decided s)
  for n in [1, 2, 3, 4] do
    for s in lists [.created ada .gitHub ⟨30⟩ from_, .created ada .gitHub ⟨40⟩ from_, .refreshed ⟨60⟩, .invalidated, .expired] n do IO.println (evolved s)
end SessionCases

def main (args : List String) : IO UInt32 := do
  if args = ["todo"] then TodoCases.print; return 0
  if args = ["session"] then SessionCases.print; return 0
  if let [a, b] := args then
    let mut bad := false
    for (shape, file, path) in [(years21, years21File, a), (years91, years91File, b)] do
      let out := answer (shape.accept Sha256.digest owner [file] [← IO.FS.readFile path])
      IO.println out
      unless out.startsWith "accepted" do bad := true
    return if bad then 1 else 0
  -- every combination of facts, for one file and for two
  let file := of good
  let files : List SourceFile :=
    ["here", "", " \t"].flatMap fun origin =>
    [file.checksum, "", "66d3", String.ofList (List.replicate 64 'g')].flatMap fun checksum =>
    [none, some .noneStated, some (.stated "CC0"), some (.stated " ")].flatMap fun licence =>
    [none, some ⟨2026, 12, 24⟩, some ⟨2026, 2, 29⟩, some ⟨2024, 2, 29⟩].map fun downloaded =>
      ⟨origin, checksum, licence, downloaded⟩
  for f in files do for owner in ["a", ""] do IO.println (show_ owner [f] [good] true false)
  for f in files.take 40 do IO.println (show_ "a" [file, f] [good, good] true false)
  for (fs, ts) in [([], []), ([], [good]), ([file], []), ([file], [good, good]), ([file], [good ++ " "]), ([file, file], [good, good])] do
    IO.println (show_ "a" fs ts true false)
  for y in [0, 1, 1900, 2000, 2023, 2024] do for m in [0, 1, 2, 4, 12, 13] do for d in [0, 1, 28, 29, 30, 31, 32] do
    IO.println (show_ "a" [{ file with downloaded := some ⟨y, m, d⟩ }] [good] true false)
  -- what can stand in one place, in both ways of writing
  for text in ["70.2", "0", "007", "70", "70.", ".2", "70.2345", "70.234", "-70.2", "+70.2", "1e3", "NaN", "inf", "many", "?", "", " ",
      "70,2", "7 0", "٣", "1.2.3", "0.001", "99999.999"] do
    for marked in [false, true] do
      for (named, old) in [(true, good), (false, spaced)] do
        let t := old.replace "70.2" text
        IO.println (show_ "a" [of t] [t] named marked)
  -- what can be wrong with the whole
  for (old, new) in [("1902", "1901"), ("1902", "1903"), ("1902", "1904"), ("1902", "x"), ("1902", ""), ("1902", "19 02"), ("1902", "01902"),
      ("1903", "1903 1"), ("1902, 9.8, 70.2\n", ""), ("1902 70.2  9.8\r\n", ""), ("Hare", "Hares"), ("Year", "year"), ("Lynx", ""),
      ("Year, Lynx, Hare\n", ""), ("Year, Lynx, Hare", "Hare,Year,Lynx"), ("Year, Lynx, Hare", "Year, Lynx, Hare, Hare"), ("# a remark", " # a remark"),
      ("77.4", "77.4\n1903, 1, 1\n1902, 1, 1"), ("35.2", "35.2\n1950 1 1\n1899 2 2"), ("77.4", "77.4\n1950, 1, 1"), ("\n", "\r\n"), ("\n", " \n"), ("\n", "\n\n"), ("\n", "\n#\n"), ("1901", "1900")] do
    for (named, text) in [(true, good), (false, spaced)] do
      let t := text.replace old new
      IO.println (show_ "a" [of t] [t] named false)
  -- columns
  let year : Column := layout.columns.headD ⟨"year", .wholeNumber, none, ""⟩
  for unit in [none, some .none, some (.unit "t"), some (.unit " ")] do for meaning in ["m", ""] do for kind in [Kind.text, .decimal] do
    for key in [["year"], [], ["month"], ["year", "year"], ["year", "month"]] do
      IO.println (showLayout ⟨[{ year with unit, meaning, kind }], key⟩)
  IO.println (showLayout ⟨[], ["year"]⟩); IO.println (showLayout layout)
  return 0
