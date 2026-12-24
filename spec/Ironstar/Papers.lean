import Ironstar.Data

/-!
# Papers

Which papers belong to a project, and how that is known. The table stands beside the
data sets: neither `Shape.accept` nor `Run.decide` looks at it, so a missing paper
stops nothing, and no link has to be confirmed before the data are used.
-/
namespace Ironstar

/-- A project in an archive, such as `PRJNA698642`. -/
structure Project where
  value : String
  deriving DecidableEq, Repr

structure Paper where
  doi : String
  deriving DecidableEq, Repr

/-- A data set can come from several projects, and one project can give several. -/
structure FromProject where
  data : DataSetId
  project : Project
  deriving DecidableEq, Repr

/-- How a link is known. A paper that only mentions a project may just have used its
data again. -/
inductive How where
  /-- The archive's own record of the project names the paper. -/
  | named
  /-- The paper's text mentions the project. -/
  | mentioned
  /-- A person knew it. -/
  | told
  deriving DecidableEq, Repr

structure PaperLink where
  paper : Paper
  how : How
  /-- The person who looked at the paper and confirmed the link. -/
  confirmedBy : Option String
  deriving DecidableEq, Repr

/-- What looking came to. An empty answer and no answer are different entries. -/
inductive LookedUp where
  | found (first : PaperLink) (more : List PaperLink)
  | noneFound
  | searchFailed (why : String)
  deriving DecidableEq, Repr

/-- One entry: who or what was asked about a project, when, and what came of it. -/
structure PaperEntry where
  project : Project
  /-- Such as "GEO" or "Europe PMC". -/
  asked : String
  on : Day
  came : LookedUp
  deriving DecidableEq, Repr

/-- What is known of a project's papers. -/
inductive KnownPapers where
  | links (all : List PaperLink)
  /-- All that were asked answered, and none knew a paper. -/
  | none
  /-- No paper, but a search failed, so there may be one. -/
  | searchFailed
  | neverLooked
  deriving DecidableEq, Repr

/-- Of each place that was asked, its last answer. That a later search failed takes back
nothing. The entries stand in the order in which they were written. -/
def lastAnswers (entries : List PaperEntry) (project : Project) : List LookedUp :=
  let ofProject := entries.filter (·.project = project)
  (ofProject.map (·.asked)).eraseDups.filterMap fun place =>
    let came := (ofProject.filter (·.asked = place)).map (·.came)
    (came.filter fun | .searchFailed _ => false | _ => true).getLast?.or came.getLast?

def LookedUp.links : LookedUp → List PaperLink
  | .found first more => first :: more
  | _ => []

/-- A link that a person confirmed stays, whatever a later search says. -/
def papersOf (entries : List PaperEntry) (project : Project) : KnownPapers :=
  let answers := lastAnswers entries project
  let confirmed := (entries.filter (·.project = project)).flatMap (·.came.links.filter (·.confirmedBy.isSome))
  let links := (confirmed ++ answers.flatMap (·.links)).eraseDups
  if answers = [] then .neverLooked
  else if links ≠ [] then .links links
  else if answers.any (fun | .searchFailed _ => true | _ => false) then .searchFailed
  else .none

end Ironstar
