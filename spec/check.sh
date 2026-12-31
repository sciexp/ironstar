#!/usr/bin/env bash
# Builds the specification, compares it with the source (names, pictures of flows, cases,
# crates), and breaks it on purpose: every fault below must be noticed by an example, by a
# rule of the crates, or by the lists of names.
#   check.sh            both
#   check.sh source     only the comparison with the source, which is quick
#   check.sh faults     only the faults, which need nothing of the Rust
set -euo pipefail
((BASH_VERSINFO[0] >= 5)) || { echo "this needs a newer bash, such as that of \`nix develop\`"; exit 2; }
cd "$(dirname "$0")"
part=${1:-both}
case $part in both | source | faults) ;; *) echo "not a part: $part"; exit 2 ;; esac
lake build -q
if grep -rnE '\b(sorry|admit|axiom|native_decide|opaque|unsafe|partial)\b' Ironstar Names.lean; then
  echo "something is left unproven"; exit 1
fi

if [ "$part" != faults ]; then
item() { # is there a public item of this name in the crate, or re-exported by it?
  local crate=${1%%::*} name=${1##*::}
  local public='pub '
  [[ $1 == *::*::* ]] && public='(pub |^    )' # what a trait offers has no `pub` of its own
  grep -rsqE "$public(async )?(struct|enum|trait|fn|type|const) $name\b|pub use .*\b$name\b" "../crates/${crate//_/-}/src"
}
n=0
while read -r state path; do
  n=$((n + 1))
  case $state in
    exists|in-force) item "$path" || { echo "missing in the Rust: $path"; exit 1; } ;;
    planned) if [[ $path != *::*::* ]] && item "$path"; then echo "is listed as planned and exists already: $path"; exit 1; fi ;;
  esac
done < <(.lake/build/bin/names)
[ "$n" -gt 0 ] || { echo "no names were compared"; exit 1; }
echo "$n Rust names compared"

drawn=$(mktemp -d); .lake/build/bin/flows "$drawn"
for f in "$drawn"/*.svg; do cmp -s "$f" "flows/${f##*/}" || { echo "a picture is out of date, write it again with: .lake/build/bin/flows flows"; exit 1; }; done
[ "$(ls flows | wc -l)" -eq "$(ls "$drawn" | wc -l)" ] || { echo "a picture has no flow"; exit 1; }; rm -rf "$drawn"
echo "$(ls flows | wc -l | tr -d ' ') pictures of flows are as played"

manifests() { # who names whom, from the manifests
  python3 - <<'P'
import glob, tomllib
all_ = [tomllib.load(open(p, "rb")) for p in glob.glob("../crates/*/Cargo.toml")]
names = {c["package"]["name"] for c in all_}
print("\n".join(sorted(f"{c['package']['name']} -> {d}" for c in all_ for d in c.get("dependencies", {}) if d in names)))
P
}
[ -n "$(manifests)" ] || { echo "no crates were compared"; exit 1; }
cases=../crates/ironstar-run/tests/data-cases.jsonl
diff "$cases" <(.lake/build/bin/cases) >/dev/null || { echo "the cases are not what the Lean prints: .lake/build/bin/cases > $cases"; exit 1; }
for pair in run:run todo:todo session:session session:door session:key workspace:workspace workspace:name analytics:analytics event-store:sent :ingestion; do
  crate=${pair%:*} area=${pair#*:} file=../crates/ironstar${crate:+-$crate}/tests/$area-cases.jsonl
  diff "$file" <(.lake/build/bin/cases $area) >/dev/null || { echo "the cases are not what the Lean prints: .lake/build/bin/cases $area > $file"; exit 1; }
  echo "$(wc -l < "$file") $area cases are as the Lean prints them"
done
echo "$(wc -l < "$cases") cases for the Rust are as the Lean prints them"
diff <(.lake/build/bin/crates now | LC_ALL=C sort) <(manifests | LC_ALL=C sort) || { echo "the dependencies between the crates differ from Crate.today"; exit 1; }
if cmp -s <(.lake/build/bin/crates) <(.lake/build/bin/crates now); then echo "the change of the crates is complete: delete the list \`today\`"; exit 1; fi
echo "the crates of today are as listed"

fi
[ "$part" != source ] || exit 0

work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
copy=$work/lean
change() { # file, old text, new text: in a copy
  rm -rf "$copy"; cp -R . "$copy"
  python3 - "$copy/$1" "$2" "$3" <<'P'
import sys
p, old, new = sys.argv[1:]; s = open(p).read()
assert s.count(old) == 1, f"the text to change occurs {s.count(old)} times: {old}"
open(p, "w").write(s.replace(old, new))
P
}
# A fault must change the result of a case that was tried. A law that no longer
# compiles proves nothing: its proof may only have lost its form.
broken_alone() { # what is broken, the module that tries it, then as for `change`
  copy=$(mktemp -d "$work/XXXXXX"); trap 'rm -rf "$copy"' EXIT
  change "$3" "$4" "$5"
  local module=${3%.lean}; module=${module//\//.}
  cd "$copy"
  lake build -q "$module" >/dev/null 2>&1 || { echo "does not compile, so it shows nothing: $1"; exit 1; }
  if lake build "Ironstar.$2" >out 2>&1; then echo "NOT NOTICED: $1"; exit 1; fi
  grep -qE "error: Ironstar/$2\.lean:[0-9]+:[0-9]+: (Tactic .decide. proved that the proposition|Tactic .decide. failed|Expression|in no list|Type mismatch|Not a definitional)" out ||
    { echo "failed for another reason: $1"; grep error out | head -3; exit 1; }
  echo "noticed: $1"
}
# As many at once as there are processors for it.
at_once=${NIX_BUILD_CORES:-0}; [ "$at_once" -gt 0 ] || at_once=$(getconf _NPROCESSORS_ONLN)
running=0
one_ended() { wait -n || { wait; exit 1; }; running=$((running - 1)); }
broken() {
  if [ "$running" -ge "$at_once" ]; then one_ended; fi
  (broken_alone "$@") &
  running=$((running + 1))
}
L=Ironstar/Log.lean
broken "a late decision is saved" Tried $L 'else if a.expected < log.versionOf a.stream then' 'else if a.expected + 9 < log.versionOf a.stream then'
broken "a repetition is saved again" Tried $L '| some receipt => (log, .known receipt)' '| some receipt => ({ log with events := log.events ++ log.record a now }, .known receipt)'
broken "a decision from another life is saved" Tried $L 'if a.life ≠ log.life ∨ log.versionOf a.stream < a.expected then (log' 'if log.versionOf a.stream < a.expected then (log'
broken "a decision on more events than there are is saved" Tried $L 'log.versionOf a.stream < a.expected then (log' 'log.versionOf a.stream + 9 < a.expected then (log'
broken "a new event takes the last position again" Tried $L 'position := log.lastPosition + i + 1' 'position := log.lastPosition + i'
broken "versions jump" Tried $L 'version := a.expected + i + 1' 'version := a.expected + i + 2'
broken "a reader gets his last event twice" Tried $L '(place.position < ·.position)' '(place.position ≤ ·.position)'
broken "a reader of another life gets events" Tried $L 'if place.life = log.life ∧ place.position' 'if place.position'
broken "a reader ahead of the log is told that he is up to date" Tried $L '∧ place.position ≤ log.lastPosition then' '∧ place.position ≤ log.lastPosition + 9 then'
broken "a command sent again is decided again" Tried $L '| some receipt => .known receipt' '| some _ => .nothingToDo'
broken "the request names another version" Tried $L 'expected := read.events.length' 'expected := read.events.length + 1'
broken "a command sent again begins a second stream" TodoTried $L 'match log.events.filter (·.command = sent.id) with' 'match (log.ofStream ⟨kind, ""⟩).filter (·.command = sent.id) with'
broken "something else passes under an id that was used" TodoTried $L 'if first.request = sent.request ∧ first.stream.kind = kind then' 'if first.stream.kind = kind then'
broken "an id that was used is free for something else" TodoTried $L '      else .another' '      else .never'
broken "an id passes for another kind of stream" Tried $L '∧ first.stream.kind = kind then' '∧ (first.stream.kind = kind ∨ kind = "run") then'
broken "a step of the program is looked for in the whole log" Tried $L '  | .step _ => .never
  | .given .. =>
    match' '  | _ =>
    match'
broken "a stream takes events after its end" Tried $L '(log.ofStream stream).any (IsFinal.isFinal ·.event)' '(log.ofStream stream).getLast?.any (IsFinal.isFinal ·.event)'
F=Ironstar/Feed.lean
broken "a page of another life is added to" Tried $F '| .events all => (Page.blank v life).add v all' '| .events all => { page with place := ⟨life, 0⟩ }.add v all'
broken "a page reads from the beginning onto what it shows" Tried $F '| .events later => page.add v later' '| .events _ => page.add v log.events'
broken "a page without news loses its place" Tried $F '.getD page.place.position' '.getD 0'
broken "an old page that arrives late is shown" Tried $F '∧ arrived.place.position ≤ shown.place.position' '∧ arrived.place.position + 9 ≤ shown.place.position'
broken "a page stays frozen after the log was put back" Tried $F 'if arrived.place.life = shown.place.life ∧' 'if'
broken "progress is shown after the end" Tried $F 'if goesOn page.state then value else none' 'if goesOn page.state || true then value else none'
broken "pages are woken that do not follow the change" Tried $F '| .kind name, changed => name = changed.kind' '| .kind _, _ => true'
W=Ironstar/Workflow.lean
broken "a request is saved and its workflow is not" Tried $W '(⟨log, file.started ++ askedFor (file.log.record a now)⟩, .saved receipt)' '(⟨log, file.started⟩, .saved receipt)'
broken "a repetition starts a second workflow" Tried $W '| (log, answer) => ({ file with log }, answer)' '| (log, answer) => (⟨log, file.started ++ askedFor (file.log.record a now)⟩, answer)'
broken "a later end replaces the first" Tried Ironstar/Run.lean '  | .running _ _, .ended outcome => .ended outcome' '  | _, .ended outcome => .ended outcome'
broken "a run ends as canceled though nobody asked" Tried Ironstar/Run.lean '  | .finish .canceled, .running _ false => .error .notAskedToCancel
' ''
P=Ironstar/Path.lean
broken "one attempt too many" Tried $P '(plan.retries + 1 - carried.tried)' '(plan.retries + 2 - carried.tried)'
broken "a request sent again starts a second run" Flows $P '    | .same .. | .another => file
    | .never =>' '    | _ =>'
broken "a step that was done is done again" Tried $P '  | .waiting _ _ => .start' '  | .waiting _ _ => .finish .canceled'
broken "a page takes events of other runs" Tried $P 'if r.stream = run.stream then state.evolve r.event else state' 'if r.stream = run.stream then state else state.evolve r.event'
broken "a run that was given up stays open because it only waited" Flows $P '| .waiting .. => .start' '| .waiting .. => .done'
broken "a run that was given up counts as failed though its stop was asked for" Flows $P 'if asked then .canceled else .failed failure' 'if asked && !asked then .canceled else .failed failure'
V=Ironstar/Verdict.lean
broken "a missing result hides a misfit" VerdictTried $V '.misfit, .worseThanControl, .resultMissing,' '.resultMissing, .misfit, .worseThanControl,'
broken "an unsound fit speaks of the model" VerdictTried $V '[.noSense, .notSound, .misfit,' '[.noSense, .misfit, .notSound,'
broken "a check that does not apply counts as passed" VerdictTried $V '| .notApplicable => none' '| .notApplicable => some .yes'
broken "a model that would be missed counts as noticed" VerdictTried $V '(500 ≤ ·)' '(100 ≤ ·)'
broken "checks that alarm too easily are heard" VerdictTried $V '(· ≤ 50)' '(· ≤ 500)'
broken "a prediction as uncertain as an observation counts as determined" VerdictTried $V 'p.spread < p.error' 'p.spread ≤ p.error'
broken "worse than one control is forgotten" VerdictTried $V 'if .clearlyWorse ∈ controls then .clearlyWorse' 'if controls = [.clearlyWorse] then .clearlyWorse'
broken "no difference seen, though nobody knows how closely one looked" VerdictTried Ironstar/Compare.lean 'wouldNotice.map .indistinguishable' 'some (.indistinguishable (wouldNotice.getD 0))'
D=Ironstar/Data.lean
broken "a data set without an owner is taken" DataTried $D 'unless_ (filledIn d.owner) .owner ++' ''
broken "blanks count as filled in" DataTried $D 'text.toList.any (!·.isWhitespace)' '!text.isEmpty'
broken "a missing license is overlooked" DataTried $D 'unless_ (f.license.any fun' 'unless_ (f.license.all fun'
broken "a missing day is overlooked" DataTried $D 'f.downloaded.any (·.exists_)' 'f.downloaded.all (·.exists_)'
broken "only the first file is looked at" DataTried $D '(d.files.zipIdx.flatMap' '((d.files.take 1).zipIdx.flatMap'
broken "a column without a unit is taken" DataTried $D 'unless_ (c.unit.any fun' 'unless_ (c.unit.all fun'
broken "a key that is no column is taken" DataTried $D ' && d.layout.key.all (d.layout.columns.map (·.name)).contains) .key' ') .key'
broken "another file than the described one is taken" DataTried $D 'texts.map sha256 = files.map (·.checksum)' '(texts.map sha256).length = files.length'
broken "an incomplete description counts, if it is in the log" DataTried $D ' ∧ r.event.description.lacks = [] then some' ' then some'
broken "a new version takes any table" DataTried $D 'else if command.table.name = ⟨command.data, many + 1⟩ then' 'else if command.table.name.data = command.data then'
broken "the newest table once more is a new version" DataTried $D 'if many ≠ 0 ∧ command.table.name = ⟨command.data, many⟩ then .ok []' 'if many ≠ 0 ∧ command.table.name = ⟨command.data, many⟩ then .ok [⟨command.set.description, command.table, command.readBy⟩]'
broken 'a word for "not known" is taken as it stands' KnownTried Ironstar/Known.lean '  | some (_, why) => .ok (.missing why)' '  | some (_, _) => .ok (.value text)'
broken "capital letters make another word" KnownTried Ironstar/Known.lean 'text.trimAscii.toString.toLower' 'text.trimAscii.toString'
broken "an empty place is taken as a word" KnownTried Ironstar/Known.lean 'if (plain text).isEmpty then .error .noReason else .ok (.value text)' '.ok (.value text)'
broken "codes are looked up in any release" KnownTried Ironstar/Known.lean 'if ontology.release ≠ named then' 'if ontology.release.ontology ≠ named.ontology then'
broken "a code that does not exist is dropped" KnownTried Ironstar/Known.lean '← codes.mapM ontology.find⟩' 'codes.filterMap fun c => (ontology.find c).toOption⟩'
broken "a withdrawn code passes as unknown" KnownTried Ironstar/Known.lean '  else .error (.withdrawnCode code)' '  else .error (.noSuchCode code)'
broken "a sum that differs is taken" KnownTried Ironstar/Known.lean 'if (sum - added).abs ≤ off then' 'if sum - added ≤ off then'
broken "counts may be off as estimates may" KnownTried Ironstar/Known.lean 'read Count.read width 0 stated numbers' 'read Count.read width 1 stated numbers'
broken "a place named twice is taken" KnownTried Ironstar/Known.lean 'if a < b then firstOutOfOrder' 'if a ≤ b ∧ (a < b ∨ a = 1) then firstOutOfOrder'
broken "what is not listed counts as 1" KnownTried Ironstar/Known.lean '.getD 0' '.getD 1'
broken "a table is given a layout it has no rule for" KnownTried Ironstar/Layouts.lean '  | none => table' '  | none => { table with layout := now }'
broken "an added column is given without a reason" KnownTried Ironstar/Layouts.lean ' ∧ filledIn why then' ' ∧ filledIn (why ++ column.name) then'
broken "a rule may lead back to an older layout" KnownTried Ironstar/Layouts.lean 'old.version < new.version &&' ''
broken "a failed search counts as no paper" DataTried Ironstar/Papers.lean 'then .searchFailed' 'then .none'
broken "a confirmed paper is lost after a new search" DataTried Ironstar/Papers.lean '(confirmed ++ answers.flatMap (·.links))' '((confirmed.take 0) ++ answers.flatMap (·.links))'
broken "a run starts on data that may not be used" DataTried Ironstar/Run.lean '.error (.dataNotUsable unknown)' 'if unknown.length < 99 then .ok [.requested input] else .error (.dataNotUsable unknown)'
broken "a later table replaces the first" Tried $W '  | some first => (kept, first)' '  | some _ => (((run, input), table) :: kept, table)'
broken "a table is taken for another input" Tried $W 'kept.lookup (run, input)' '(List.find? (fun k => k.1.1 = run ∨ k.1.2 = input) kept).map (·.2)'
broken "a person can end a run" Flows $P 'if id.actor = command.giver then' 'if id.actor = command.giver ∨ id.actor = .person then'
broken "the workflow can ask to stop" Flows Ironstar/Run.lean '| .request _ | .askCancel => .person' '| .request _ => .person
  | .askCancel => .program'
I=Ironstar/Ingestion.lean
broken "a second request for a dataset is taken while the first goes on" IngestionTried $I '    | some other => .error (.another other.1)' '    | some _ => .ok [.requested input]'
broken "a request for one dataset keeps out those for all others" IngestionTried $I 'books.goingOn.find? (·.2 = input.data)' 'books.goingOn.find? (·.2 = input.data ∨ true)'
broken "a request finishes with a version that may not be used" IngestionTried $I ' ∧ (version, input.description) ∈ books.usable then' ' then'
broken "a request finishes with a version that is described otherwise" IngestionTried $I '(version, input.description) ∈ books.usable' 'version ∈ books.usable.map (·.1)'
broken "a request finishes with a version of another dataset" IngestionTried $I 'if version.data = input.data ∧ ' 'if '
broken "the version stays though its request could not finish" IngestionTried $I '    | _ => books' '    | _ => after'
broken "a request finishes though another version has come" IngestionTried $I '  | .error _ => books
  | .ok after =>' '  | .error _ => { books with happened := books.happened ++ [(id, .ended (.finished command.table.name))] }
  | .ok after =>'
broken "a request that has ended adds a version" IngestionTried $I '    | .ok (event :: _) => { after with happened := books.happened ++ [(id, event)] }' '    | .ok events => { after with happened := books.happened ++ events.map (id, ·) }
    | .error (.run .hasEnded) => after'
broken "a program that comes back does not ask again" IngestionTried $I 'books.request id = .ended (.finished newest.1)' '(books.request id).goesOn = false'
broken "a program relies on what another one has read" IngestionTried $I ' && input.readBy = program' ' && program = program'
broken "a file with a fault is read again and again" IngestionTried $I '  | .notKept => true
  | .refused _ | .otherProgram' '  | .notKept | .refused _ => true
  | .otherProgram'
T=Ironstar/Todo.lean
A=Ironstar/Area.lean
broken "a deleted entry comes back" TodoTried $T '  | .complete, _ => .error .cannotComplete' '  | .complete, _ => .ok [.completed]'
broken "blanks count as a text" TodoTried $T 'if text.isEmpty then' 'if typed.isEmpty then'
broken "a text one letter too long is taken" TodoTried $T 'if longest < text.length' 'if longest + 1 < text.length'
broken "a text of just the allowed length is refused" TodoTried $T 'if longest < text.length' 'if longest ≤ text.length'
broken "clearing takes what is not done" TodoTried $T '  | .clear, .active _ | .clear, .deleted => .ok []' '  | .clear, .active _ => .ok [.deleted]
  | .clear, .deleted => .ok []'
broken "clearing takes nothing" TodoTried $T 'filter (·.completed)' 'filter (!·.completed)'
broken "a deleted entry is still shown" TodoTried $T '    | _ => none' '    | (id, _) => some ⟨id, "", true⟩'
broken "a changed text loses its mark" TodoTried $T '| .completed _, .textUpdated text => .completed text' '| .completed _, .textUpdated text => .active text'
broken "an account is taken from its owner" DoorTried Ironstar/People.lean 'if person = owner then .ok [] else .error .someoneElses' 'if person = owner then .ok [] else .ok [.linked person]'
broken "a person links an account to himself" DoorTried Ironstar/People.lean '  giver _ := .program' '  giver _ := .person'
broken "whoever may use it may give rights" DoorTried Ironstar/People.lean 'rights.contains .giveRights' '!rights.isEmpty'
broken "an account is given up for another" DoorTried Ironstar/People.lean 'if owner = some person then .ok [.unlinked]' 'if owner.isSome ∧ person = person then .ok [.unlinked]'
broken "the last one takes from himself the right to give rights" DoorTried Ironstar/People.lean 'if right = .giveRights ∧ giver.person = person then' 'if right = .giveRights ∧ giver.person = person ∧ held = [] then'
broken "an account is linked to whoever has left his session open" DoorTried Ironstar/Door.lean 'if signedIn = some person then .ok (some person)' 'if signedIn = some person ∨ person = person then .ok (some person)'
broken "the log names another giver" DoorTried Ironstar/People.lean 'else [.given right giver.person])' 'else [.given right ⟨giver.person.val ++ "x"⟩])'
broken "an account that is somebody's is linked to another" DoorTried Ironstar/People.lean 'if owner = person then .ok person' 'if owner = person ∨ person = person then .ok person'
broken "whoever comes first may give rights" DoorTried Ironstar/People.lean 'if named ∈ accounts then [.use, .giveRights] else written' 'if named ∈ accounts ∨ written = [] then [.use, .giveRights] else written'
broken "an account of another server with the same subject passes" DoorTried Ironstar/People.lean 'if named ∈ accounts then [.use' 'if named.subject ∈ accounts.map (·.subject) then [.use'
broken "a new person may use everything" DoorTried Ironstar/People.lean 'if .use ∈ rightsOf person then .in_' 'if .use ∈ rightsOf person ∨ rightsOf person = [] then .in_'
broken "a page shows what others have made" DoorTried Ironstar/People.lean 'log.events.filter fun r => log.isHis person r.stream' 'log.events.filter fun r => (log.begunBy r.stream).isSome || log.isHis person r.stream'
broken "another one writes on what is mine" DoorTried Ironstar/People.lean '(log.ofStream stream).isEmpty || log.isHis person stream' '(log.ofStream stream).isEmpty || (log.begunBy stream).isSome || log.isHis person stream'
broken "a token of another server is taken" DoorTried Ironstar/Door.lean 'if token.issuer ≠ trusted.issuer then .error .otherIssuer' 'if token.issuer.isEmpty ∧ trusted.issuer = token.issuer then .error .otherIssuer'
broken "a token for another program is taken" DoorTried Ironstar/Door.lean 'else if token.audience ≠ [trusted.client] then' 'else if token.audience = [] ∧ trusted.client = trusted.client then'
broken "a token without our nonce is taken" DoorTried Ironstar/Door.lean 'else if token.nonce ≠ some asked.nonce then' 'else if token.nonce.any (· ≠ asked.nonce) then'
broken "an old token is taken" DoorTried Ironstar/Door.lean 'token.expires.millis ≤ now.millis' 'token.expires.millis + 1 ≤ now.millis'
broken "an old sign-in proves something" DoorTried Ironstar/Door.lean 'asked.began.millis ≤ at_.millis ∧' 'asked.began.millis ≤ at_.millis + 1 ∧'
broken "a sign-in of tomorrow proves something" DoorTried Ironstar/Door.lean '∧ at_.millis ≤ now.millis + Token.ahead' '∧ at_.millis ≤ at_.millis + Token.ahead'
broken "a proof without a passkey" DoorTried Ironstar/Door.lean '(token.how.contains "mfa" ∧' '(token.how ≠ [] ∧'
broken "another person proves for me" DoorTried Ironstar/Door.lean 'if owner = some person then some command else none' 'if owner.isSome ∧ person = person then some command else none'
broken "an answer begun in another browser is taken" DoorTried Ironstar/Door.lean 'if browser ≠ state then (rest' 'if browser.isEmpty ∧ browser ≠ state then (rest'
broken "an answer is taken twice" DoorTried Ironstar/Door.lean 'let rest := kept.filter (·.state ≠ state)' 'let rest := kept.filter fun _ => true'
broken "he is sent to another site" DoorTried Ironstar/Door.lean 'if next = '\''/'\'' ∨ next = '\''\\'\'' ∨' 'if next = '\''\\'\'' ∨'
broken "signing out there ends nothing when only the session is named" DoorTried Ironstar/Door.lean 'out.subject.all (· = account.subject)' 'out.subject.any (· = account.subject)'
broken "signing out there ends the sessions of others" DoorTried Ironstar/Door.lean 'out.session.all (fun s => there = some s ∨' 'out.session.all (fun s => there = some s ∨ s = s ∨'
broken "a token for signing in signs out" DoorTried Ironstar/Door.lean ' && out.nonce.isNone &&' ' &&'
S=Ironstar/Session.lean
broken "a session is over one moment too late" SessionTried $S 'if now.millis < expires.millis then some user' 'if now.millis ≤ expires.millis then some user'
broken "a session is ended before its time" SessionTried $S 'if expires.millis ≤ now.millis then' 'if expires.millis ≤ now.millis + 1 then'
broken "a person says himself who he is" SessionTried $S '| .create .. | .refresh .. | .expire _ | .endedThere => .program' '| .create .. => .person | .refresh .. | .expire _ | .endedThere => .program'
broken "a session whose time is over is given more" SessionTried $S 'if now.millis < expires.millis then .ok [.refreshed new] else .error .expired' 'if now.millis < expires.millis then .ok [.refreshed new] else .ok [.refreshed new]'
broken "a refresh does nothing" SessionTried $S '| .active user account _, .refreshed expires => .active user account expires' '| .active user account old, .refreshed _ => .active user account old'
broken "signing out leaves the session open" SessionTried $S '| .active .., .invalidated => .invalidated' '| .active user account expires, .invalidated => .active user account expires'
broken "an ended session begins again" SessionTried $S '| .none, .created user account expires => .active user account expires' '| _, .created user account expires => .active user account expires'
K=Ironstar/Keys.lean
broken "an ended key opens again" KeysTried $K '  | .made person .., .ended => .ended person' '  | .made person name scope alone ends, .ended => .made person name scope alone ends'
broken "a key opens for one moment too long" KeysTried $K 'ends.all (now.millis < ·.millis)' 'ends.all (now.millis ≤ ·.millis)'
broken "a key opens for somebody who may not come in" KeysTried $K ' ∧ (standing person).now ∧ !(standing person).lost then' ' ∧ ((standing person).now ∨ (standing person).lost) then'
broken "old keys open again when he gets the right back" KeysTried $K ' ∧ !(standing person).lost then' ' then'
broken "a key forgets that one run uses it" KeysTried $K '.key hash scope alone⟩' '.key hash scope (alone && false)⟩'
broken "a key does what is not on its list" KeysTried $K '  | .only rights, right => rights.contains right' '  | .only rights, _ => !rights.isEmpty'
broken "everything has a right that takes its own tick" KeysTried $K 'fun right => (right, Tick.ownOnly) ∉ declared)' 'fun _ => true)'
broken "a right that is declared twice escapes its own tick" KeysTried $K '((declared.map (·.1)).filter fun right => (right, Tick.ownOnly) ∉ declared)' '((declared.filter (·.2 ≠ .ownOnly)).map (·.1))'
broken "everything leaves out what is not ticked in the form" KeysTried $K 'fun right => (right, Tick.ownOnly) ∉ declared)' 'fun right => (right, Tick.set) ∈ declared ∧ (right, Tick.ownOnly) ∉ declared)'
broken "everything has a right that the program does not declare" KeysTried $K '  | .all => .only ((declared' '  | .all => if (declared.map (·.2)).contains .ownOnly = false then .all else .only ((declared'
broken "a key is judged by what was stored" KeysTried $K 'fun principal => (principal.withWhatItHas declared).may id needs' 'fun principal => (principal.withWhatItHas declared).may id needs || principal.may id needs'
broken "a key with everything makes keys" KeysTried $K '    | .page proved => proved = some command
    | .key .. => false' '    | .page proved => proved = some command
    | .key _ scope _ => match scope with | .all => true | _ => false'
broken "a key does what belongs to the page" KeysTried $K '    | .page _ => true
    | .key .. => false' '    | .page _ => true
    | .key _ scope _ => match scope with | .all => true | _ => false'
broken "a proof for one command serves for another" KeysTried $K 'proved = some command' 'proved.isSome ∧ command = command'
broken "somebody ends the keys of another" KeysTried $K '| .page _ => principal.person = person' '| .page _ => principal.person = person ∨ person = person'
broken "a key ends keys" KeysTried $K '    | .page _ => principal.person = person
    | .key .. => false' '    | .page _ => principal.person = person
    | .key .. => principal.person = person'
broken "a key is made without a proof" KeysTried $K '  | .make .. => .proof' '  | .make .. => .page'
broken "a key without any right is made" KeysTried $K '| .only [] => true' '| .only [] => false'
broken "a key is made that is over already" KeysTried $K '(·.millis ≤ now.millis)' '(·.millis < now.millis)'
broken "ending twice is refused" KeysTried $K '  | .end_, .ended _ => .ok []' '  | .end_, .ended _ => .error .noKey'
broken "what was under way is written after the end" KeysTried $K '  | key, .ofKey event :: rest => writtenBy declared hash (key.evolve event) rest' '  | key, .ofKey _ :: rest => writtenBy declared hash key rest'
broken "a key that was put back stays open" KeysTried $K 'all.map (·.evolve .ended)' 'all'
W=Ironstar/Workspace.lean
broken "a name of blanks is taken" WorkspaceTried $W 'if text.isEmpty ∨ longest < text.length then none' 'if longest < text.length then none'
broken "a private workspace stays private" WorkspaceTried $W '| .active name owner _, .visibilityChanged _ new => .active name owner new' '| .active name owner old, .visibilityChanged _ _ => .active name owner old'
broken "a chart is put on twice" WorkspaceTried $W 'if board.has placement.chart then []' 'if board.has "" then []'
broken "a chart goes to a tab that is not there" WorkspaceTried $W 'else if !board.hasTab tab then .error .tabNotFound' 'else if board.tabs.isEmpty then .error .tabNotFound'
broken "moving one chart moves all" WorkspaceTried $W 'if p.chart = chart then { p with tab := some tab } else p' 'if p.chart = chart then { p with tab := some tab } else { p with tab := some tab }'
broken "a tab goes and leaves its charts" WorkspaceTried $W 'charts := board.charts.filter (·.tab ≠ some tab)' 'charts := board.charts'
broken "a tab goes and takes all tabs' charts" WorkspaceTried $W '(·.tab ≠ some tab)' '(fun p => p.tab = none ∧ p.tab ≠ some tab)'
broken "a deleted query can be renamed" WorkspaceTried $W '| .kept .., .deleted => .absent' '| .kept w n s d, .deleted => .kept w n s d'
broken "settings can be set up only once" WorkspaceTried $W '  | .initialize, .set .. => .ok []
  | .setTheme' '  | .initialize, .set .. => .error .notInitialized
  | .setTheme'
broken "a setting is changed before there are any" WorkspaceTried $W '| .setTheme new, .set theme _ _ => .ok' '| .setTheme _, .none => .ok [] | .setTheme new, .set theme _ _ => .ok'
broken "the usual catalog cannot be taken back" WorkspaceTried $W '| .set _ layout, .defaultCatalogCleared => .set Option.none layout' '| .set catalog layout, .defaultCatalogCleared => .set catalog layout'
Q=Ironstar/Analytics.lean
broken "a chosen catalog cannot be exchanged" AnalyticsTried $Q '.ok (if new = uri then [] else [.selected new])' '.ok (if new = uri then [] else [])'
broken "the old catalog's data sets stay" AnalyticsTried $Q '| _, .selected uri => .active uri []' '| .active _ datasets, .selected uri => .active uri datasets | .none, .selected uri => .active uri []'
broken "an ended query blocks the next" AnalyticsTried $Q '| .start question, _ => .ok [.started question]' '| .start question, .idle => .ok [.started question] | .start _, _ => .error .ended'
broken "a second query is begun beside the first" AnalyticsTried $Q '| .start _, .pending _ | .start _, .executing _ => .error .alreadyInProgress' '| .start _, .pending _ => .error .alreadyInProgress'
broken "an answer to another query is taken" AnalyticsTried $Q 'if question.id = id then .ok [event] else .error .otherQuery' 'if question.id = id then .ok [event] else .ok [event]'
broken "a canceled query counts as answered" AnalyticsTried $Q 'if question.id = id then { session with status := .canceled id reason } else session' 'if question.id = id then ⟨.canceled id reason, session.answered + 1⟩ else session'
broken "a late ending of another query is kept" AnalyticsTried $Q 'if question.id = id then { session with status := .canceled id reason } else session' 'if question.id = id then { session with status := .canceled id reason } else ⟨.canceled id reason, 0⟩'
broken "a canceled query is missing in the history" AnalyticsTried $Q '| .pending question, .canceled .. | .pending question, .failed .. | .executing' '| .pending question, .failed .. | .executing'
broken "a waiting query that was cut off stays open" AnalyticsTried $Q '| .pending question | .executing question => some' '| .executing question => some'
broken "a person answers his own query" AnalyticsTried $Q '| .begin _ | .complete .. | .fail .. => .program' '| .complete .. => .person | .begin _ | .fail .. => .program'
broken "a command sent again is told that it was something else" TodoTried $A '| .same .. => (log, .known)' '| .same .. => (log, .another)'
broken "a command from the wrong hand is taken" TodoTried $A 'if id.actor ≠ area.giver command then' 'if id.actor ≠ area.giver command ∧ False then'
broken "a change goes to the first entry" TodoTried $A 'if id = stream then (id, f state) :: rest' 'if id = stream ∨ id = "a" then (id, f state) :: rest'
while [ "$running" -gt 0 ]; do one_ended; done
G=Ironstar/CrateGraph.lean
# The rules of the crates stand beside the graphs and are settled by `decide`, so here the changed
# module itself must fail, and because the named rule became false, and no other.
broken_graph() ( # the rule, what is broken, old text, new text
  change $G "$3" "$4"
  cd "$copy"
  if lake build Ironstar.CrateGraph >out 2>&1; then echo "NOT NOTICED: $2"; exit 1; fi
  false=$(sed -nE 's/^error: Ironstar\/CrateGraph\.lean:([0-9]+):[0-9]+: Tactic .decide. proved that the proposition.*/\1/p' out |
    while read -r line; do head -n "$line" $G | sed -nE 's/^theorem ([a-z_]+).*/\1/p' | tail -1; done)
  [ "$false" = "$1" ] || { echo "failed for another reason: $2"; echo "false: $false"; grep error out | head -3; exit 1; }
  echo "noticed by $1: $2"
)
broken_graph foundations_use_foundations "a foundation uses the database" '| run | analytics | session | todo | eventBus =>' '| run => [core, database]
  | analytics | session | todo | eventBus =>'
broken_graph adapters_use_foundations "an adapter uses a domain" '| analysis | analyticsInfra => [core, run]' '| analysis | analyticsInfra => [core, run, session]'
broken_graph shared_knows_no_program "the door knows a program" '| door => [core, database, session,' '| door => [core, database, session, todo,'
broken_graph no_circle_today "today two crates use each other" '(door, [core,' '(door, [core, live,'
broken_graph foundations_use_foundations_today "today a foundation uses the database" '(run, [core])' '(run, [core, database])'
broken_graph adapters_use_foundations_today "today an adapter uses a domain" '(analyticsInfra, [core])' '(analyticsInfra, [core, session])'
broken_graph domains_use_no_adapter_today "today a domain uses an adapter" '(workspace, [analytics, core,' '(workspace, [analytics, core, eventStore,'
broken_graph shared_knows_no_program_today "today a shared crate knows a program" '(live, [door])' '(live, [door, todo])'
broken "a name is in no list" Realization Ironstar/Names.lean 'end Ironstar' 'def extra : Nat := 0
end Ironstar'
while [ "$running" -gt 0 ]; do one_ended; done
# And a change that changes nothing must not be noticed.
change $L 'if a.life ≠ log.life ∨ log.versionOf a.stream < a.expected then' 'if log.versionOf a.stream < a.expected ∨ a.life ≠ log.life then'
(cd "$copy" && lake build -q Ironstar.Tried) || { echo "self-test failed: a change without effect made the build fail"; exit 1; }
echo "every fault was noticed, and a harmless change was not"
