import Ironstar.Door

/-!
# Signing in, tried

By what somebody could do who wants to be another person, or to see what is his.
-/
namespace Ironstar.TriedDoor

def is {A B : Type} [BEq A] [BEq B] : Except A B → Except A B → Bool
  | .ok a, .ok b => a == b
  | .error a, .error b => a == b
  | _, _ => false

def ada : UserId := ⟨"ada"⟩
def bob : UserId := ⟨"bob"⟩
def new : UserId := ⟨"new"⟩
def us : Trusted := ⟨"https://auth.example.org", "ironstar"⟩
def adas : Account := ⟨us.issuer, "7f3a"⟩
def adasOther : Account := ⟨us.issuer, "91bc"⟩

/-! ## The token -/

def asked : Asked := ⟨"s", "n", "v", ⟨1000⟩, "/todos", .enter⟩
def token : Token := ⟨us.issuer, ["ironstar"], "7f3a", some "n", ⟨9000⟩, some ⟨500⟩, [], some "there"⟩
def seen (t : Token) (a : Asked := asked) (now : Nat := 2000) := t.check us a ⟨now⟩

#guard is (seen token) (.ok adas)
#guard is (seen { token with issuer := "https://auth.example.org.evil.example" }) (.error .otherIssuer)
#guard is (seen { token with issuer := us.issuer ++ "/" }) (.error .otherIssuer)
#guard is (seen { token with audience := ["another"] }) (.error .notForUs)
#guard is (seen { token with audience := [] }) (.error .notForUs)
#guard is (seen { token with audience := ["ironstar", "another"] }) (.error .notForUs)
#guard is (seen { token with nonce := some "m" }) (.error .otherNonce)
#guard is (seen { token with nonce := none }) (.error .otherNonce)
#guard [8999, 9000].map (fun now => is (seen token asked now) (.ok adas)) = [true, false]

/-! ## A proof for one command -/

def command : CommandId := .given ada "take his right"
def proof : Asked := { asked with purpose := .prove ada command }
def fresh : Token := { token with signedInAt := some ⟨1000⟩, how := ["pwd", "mfa"] }
#guard is (seen fresh proof) (.ok adas)
#guard is (seen { fresh with signedInAt := some ⟨999⟩ } proof) (.error .noProof)
-- Its clock is a minute ahead, and more.
#guard [62000, 62001].map (fun at_ => is (seen { fresh with signedInAt := some ⟨at_⟩ } proof) (.ok adas)) = [true, false]
#guard is (seen { fresh with signedInAt := none } proof) (.error .noProof)
#guard is (seen { fresh with how := ["pwd"] } proof) (.error .noProof)
#guard proof.purpose.proved (some ada) = some command
#guard proof.purpose.proved (some bob) = none
#guard proof.purpose.proved none = none
#guard asked.purpose.proved (some ada) = none

/-! ## The way back -/

def lookedUp (browser state : String) (now : Nat) (kept : List Asked := [asked, { proof with state := "p" }]) :=
  match takeBack kept browser state ⟨now⟩ with
  | (rest, .ok a) => (rest.map Asked.state, a.state)
  | (rest, .error .tooLate) => (rest.map Asked.state, "too late")
  | (rest, .error _) => (rest.map Asked.state, "not asked")

#guard lookedUp "s" "s" 2000 = (["p"], "s")
#guard lookedUp "s" "x" 2000 = (["s", "p"], "not asked")
-- In another browser; and then the answer is used up.
#guard lookedUp "x" "s" 2000 = (["p"], "not asked")
#guard lookedUp "s" "s" 2000 [] = ([], "not asked")
#guard [600999, 601000].map (lookedUp "s" "s") = [(["p"], "s"), (["p"], "too late")]
#guard [120999, 121000].map (lookedUp "p" "p") = [(["s"], "p"), (["s"], "too late")]

#guard ["/todos", "/", "/charts/days?x=1#y", "", "todos", "//evil.example", "/\\evil.example", "https://evil.example", "/\t/evil.example"].map ownPage
  = ["/todos", "/", "/charts/days?x=1#y", "/", "/", "/", "/", "/", "/"]

/-! ## Who it is -/

#guard is (whoCame none none new) (.ok new)
#guard is (whoCame (some ada) none new) (.ok ada)
#guard is (whoCame none (some ada) new) (.ok ada)
#guard is (whoCame (some ada) (some ada) new) (.ok ada)
#guard is (whoCame (some bob) (some ada) new) (.error .someoneElses)

def deed (n : Nat) (command : LinkCommand) (account : Account := adas) : Deed LinkCommand :=
  { stream := account.stream, id := .step s!"{n}", command }
def answers (deeds : List (Deed LinkCommand)) := (links.play ⟨"", deeds⟩).map (·.answer)

-- Two sign-ins at once by a new account: the second learns whose it is by now.
#guard answers [deed 1 (.link ada), deed 2 (.link bob)] = [.wrote [.linked ada], .refused .someoneElses]
#guard answers [deed 1 (.link ada), deed 2 (.link ada), deed 3 (.link ada) adasOther]
  = [.wrote [.linked ada], .nothingToDo, .wrote [.linked ada]]
#guard answers [deed 1 (.link ada), deed 2 (.unlink bob), deed 3 (.unlink ada), deed 4 (.unlink ada), deed 5 (.link bob)]
  = [.wrote [.linked ada], .refused .someoneElses, .wrote [.unlinked], .refused .someoneElses, .wrote [.linked bob]]
-- Another account only for him who has asked for it and is still here.
#guard is ((Purpose.link ada).linkTo (some ada)) (.ok (some ada))
#guard is ((Purpose.link ada).linkTo (some bob)) (.error .notAsked)
#guard is ((Purpose.link ada).linkTo none) (.error .notAsked)
#guard is (Purpose.enter.linkTo (some ada)) (.ok none)
-- Nobody can say himself whose an account is.
#guard (links.give ⟨⟨"first"⟩, []⟩ adas.stream (.given bob "1") (.link bob) ⟨0⟩).2 = .notYours

/-! ## Rights -/

def giving (events : List RightEvent) : List Right := rights.decider.replay events
#guard giving [] = []
#guard giving [.given .use ada, .given .giveRights ada, .taken .use ada] = [.giveRights]
#guard giving [.given .use ada, .given .use ada, .taken .use ada] = []
#guard [[], [Right.use], [.giveRights], [.use, .giveRights]].map (fun rights => (Giver.of bob rights).map (·.person))
  = [none, none, some bob, some bob]
def giver : Giver := ⟨ada, [.giveRights], rfl⟩
def given_ (n : Nat) (command : RightCommand) : Deed RightCommand := { stream := "bob", id := .given ada s!"{n}", command }
#guard (rights.play ⟨"", [given_ 1 (.give bob .use giver), given_ 2 (.give bob .use giver), given_ 3 (.take bob .use giver), given_ 4 (.take bob .use giver)]⟩).map (·.answer)
  = [.wrote [.given .use ada], .nothingToDo, .wrote [.taken .use ada], .nothingToDo]
-- He cannot take from himself what lets him give it back.
#guard is (rights.decider.decide (.take ada .giveRights giver) [.giveRights]) (.error .yourself)
#guard is (rights.decider.decide (.take ada .use giver) [.use]) (.ok [.taken .use ada])
#guard is (rights.decider.decide (.take bob .giveRights giver) [.giveRights]) (.ok [.taken .giveRights ada])
#guard held adas [adas] [] = [.use, .giveRights]
#guard held adas [adasOther, adas] [] = [.use, .giveRights]
#guard held adas [⟨"https://accounts.example.com", "7f3a"⟩] [] = []
#guard held adas [] [.use] = [.use]

def session : Session := .active ada adas ⟨30⟩
#guard entry session ⟨29⟩ (fun _ => []) = .noRight ada
#guard entry session ⟨29⟩ (fun _ => [.giveRights]) = .noRight ada
#guard entry session ⟨29⟩ (fun p => if p = ada then [.use] else []) = .in_ ada [.use]
#guard entry session ⟨29⟩ (fun p => if p = bob then [.use] else []) = .noRight ada
#guard entry session ⟨30⟩ (fun _ => [.use]) = .signIn
#guard entry .none ⟨0⟩ (fun _ => [.use]) = .signIn

/-! ## Mine -/

def on (person : UserId) (stream : String) (position version : Nat) : Recorded String :=
  ⟨position, ⟨"todo", stream⟩, version, .given person s!"{position}", "", ⟨0⟩, "e"⟩
def log : Log String := ⟨⟨"first"⟩, [on ada "a" 1 1, on bob "b" 2 1, on bob "a" 3 2, { on bob "p" 4 1 with command := .step "x" }]⟩
#guard log.begunBy ⟨"todo", "a"⟩ = some ada
#guard log.begunBy ⟨"todo", "none"⟩ = none
#guard (log.of ada).map (·.position) = [1, 3]
#guard (log.of bob).map (·.position) = [2]
#guard [("a", ada), ("a", bob), ("b", ada), ("none", bob), ("p", bob)].map (fun (s, p) => log.mayWrite p ⟨"todo", s⟩) = [true, false, false, true, false]
#guard !log.isHis ada ⟨"todo", "none"⟩

/-! ## Signed out at the server -/

def out : SignedOut := ⟨us.issuer, ["ironstar"], none, some "there", none, true⟩
def ends (out : SignedOut) (session : Session := session) (there : Option String := some "there") := out.ends us session there
#guard ends out
#guard !ends out session (some "elsewhere")
#guard !ends out session none
#guard !ends out .invalidated
-- The person everywhere, with no session named; and both.
#guard [some "there", some "elsewhere", none].all (ends { out with session := none, subject := some "7f3a" } session ·)
#guard !ends { out with session := none, subject := some "7f3a" } (.active bob adasOther ⟨30⟩)
#guard ends { out with subject := some "7f3a" }
#guard !ends { out with subject := some "91bc" }
#guard !ends { out with session := none }
-- Both are named, and of the session here it is not known where it came from.
#guard ends { out with subject := some "7f3a" } session none
#guard !ends { out with subject := some "7f3a" } session (some "elsewhere")
#guard !ends { out with issuer := "https://accounts.example.com" }
#guard !ends { out with audience := ["another"] }
#guard !ends { out with nonce := some "n" }
#guard !ends { out with saysSo := false }

end Ironstar.TriedDoor
