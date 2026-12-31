import Lean
import Ironstar.Layouts
import Ironstar.Laws
import Ironstar.Workflow
import Ironstar.Feed
import Ironstar.CrateGraph
import Ironstar.VerdictLaws
import Ironstar.Compare
import Ironstar.Papers
import Ironstar.Flow
import Ironstar.Todo
import Ironstar.Session
import Ironstar.Door
import Ironstar.Keys
import Ironstar.Workspace
import Ironstar.Analytics
import Ironstar.Ingestion

/-!
# Which Rust stands for which name

Every declaration of this specification is in exactly one of four lists:

- `inForce`: the Rust gives the same answers, and a check compares them.
- `realized`: the Rust item exists; the list does not say that it agrees.
- `planned`: the Rust item does not exist yet, or does not yet say this.
- `specOnly`: there will be none, with the reason.

A renamed or removed declaration stops this file from compiling, and so does a new
one that is in no list or in two. `check.sh source` compares the paths with the source.
-/
namespace Ironstar

/-- The Rust gives the same answers as the Lean, and a check compares them. A name enters
here only in the change that brings that comparison. Until then the older specification
describes the Rust. -/
def inForce : List (Lean.Name × String) :=
  [ (``Ingest, "ironstar_run::Ingest"), (``Ingestion, "ironstar_run::Ingestion"), (``IngestionEvent, "ironstar_run::IngestionEvent"),
    (``IngestionCommand, "ironstar_run::IngestionCommand"), (``IngestionRefusal, "ironstar_run::IngestionRefusal"),
    (``Books, "ironstar_run::Books"), (``Books.request, "ironstar_run::Books::request"), (``Ingestion.decide, "ironstar_run::Books::decide"),
    (``Books.goingOn, "ironstar_run::Books::decide"), (``Books.settled, "ironstar_run::Books::settled"),
    (``Books.give, "ironstar::application::ingestion::Ingestions"), (``Books.bring, "ironstar::application::ingestion::Ingestions"),
    (``Books.allowed, "ironstar_run::allow_decider"), (``Books.allow, "ironstar_run::allow_decider"),
    (``Run.brokenOff, "ironstar_run::Run::broken_off"), (``Day, "ironstar_run::Day"), (``License, "ironstar_run::License"),
    (``SourceFile, "ironstar_run::SourceFile"), (``Kind, "ironstar_run::Kind"),
    (``InUnit, "ironstar_run::InUnit"), (``Column, "ironstar_run::Column"),
    (``Layout, "ironstar_run::Layout"), (``Description, "ironstar_run::Description"),
    (``Lacking, "ironstar_run::Lacking"), (``Release, "ironstar_run::Release"), (``Cell, "ironstar_run::Cell"),
    (``Unreadable, "ironstar_run::Unreadable"), (``Shape, "ironstar_run::Shape"),
    (``Refused, "ironstar_run::Refused"), (``DataSet, "ironstar_run::DataSet"),
    (``filledIn, "ironstar_run::filled_in"), (``isChecksum, "ironstar_run::is_checksum"),
    (``Day.exists_, "ironstar_run::Day::exists"), (``SourceFile.lacks, "ironstar_run::SourceFile::lacks"),
    (``Column.lacks, "ironstar_run::Column::lacks"), (``Description.lacks, "ironstar_run::Description::lacks"),
    (``Shape.accept, "ironstar_run::accept"),
    (``TodoCommand, "ironstar_todo::TodoCommand"),
    (``TodoEvent, "ironstar_todo::TodoEvent"),
    (``Todo, "ironstar_todo::TodoState"),
    (``TodoRefusal, "ironstar_todo::TodoErrorKind"),
    (``TodoText, "ironstar_todo::TodoText"),
    (``TodoText.longest, "ironstar_todo::TODO_TEXT_MAX_LENGTH"),
    (``TodoText.of, "ironstar_todo::TodoText::new"),
    (``TodoItem, "ironstar_todo::TodoItemView"),
    (``Todo.decide, "ironstar_todo::todo_decider"), (``Todo.evolve, "ironstar_todo::todo_decider"),
    (``todoItems, "ironstar_todo::todo_view"),
    (``SessionEvent, "ironstar_session::SessionEvent"),
    (``Account, "ironstar_session::Account"),
    (``Session.userAt, "ironstar_session::SessionState::user_at"),
    (``Session.lasts, "ironstar_session::LASTS"),
    (``LinkCommand, "ironstar_session::LinkCommand"),
    (``LinkEvent, "ironstar_session::LinkEvent"),
    (``LinkRefusal, "ironstar_session::LinkRefusal"),
    (``evolveLink, "ironstar_session::link_decider"),
    (``decideLink, "ironstar_session::link_decider"),
    (``Account.stream, "ironstar_session::Account::stream"),
    (``whoCame, "ironstar_session::who_came"),
    (``Right, "ironstar_session::Right"),
    (``mayGiveRights, "ironstar_session::Giver::of"),
    (``Giver, "ironstar_session::Giver"),
    (``Giver.of, "ironstar_session::Giver::of"),
    (``RightCommand, "ironstar_session::RightCommand"),
    (``RightRefusal, "ironstar_session::RightRefusal"),
    (``RightEvent, "ironstar_session::RightEvent"),
    (``evolveRights, "ironstar_session::right_decider"),
    (``held, "ironstar_session::held"),
    (``Entry, "ironstar_session::Entry"),
    (``entry, "ironstar_session::entry"),
    (``Purpose, "ironstar_session::Purpose"),
    (``Purpose.isProof, "ironstar_session::Purpose::is_proof"),
    (``Asked, "ironstar_session::Asked"),
    (``Asked.lasts, "ironstar_session::Asked::LASTS"),
    (``Asked.proofLasts, "ironstar_session::Asked::PROOF_LASTS"),
    (``Token, "ironstar_session::Token"),
    (``Trusted, "ironstar_session::Trusted"),
    (``NotTaken, "ironstar_session::NotTaken"),
    (``Token.ahead, "ironstar_session::Token::AHEAD"),
    (``Token.check, "ironstar_session::Token::check"),
    (``Purpose.proved, "ironstar_session::Purpose::proved"),
    (``Purpose.linkTo, "ironstar_session::Purpose::link_to"),
    (``takeBack, "ironstar_session::take_back"),
    (``ownPage, "ironstar_session::own_page"),
    (``SignedOut, "ironstar_session::SignedOut"),
    (``SignedOut.ends, "ironstar_session::SignedOut::ends"),
    (``Session, "ironstar_session::SessionState"),
    (``Session.evolve, "ironstar_session::session_decider"),
    (``WorkspaceCommand, "ironstar_workspace::WorkspaceCommand"),
    (``WorkspaceEvent, "ironstar_workspace::WorkspaceEvent"),
    (``Workspace, "ironstar_workspace::WorkspaceState"),
    (``Workspace.decide, "ironstar_workspace::workspace_decider"),
    (``Workspace.evolve, "ironstar_workspace::workspace_decider"),
    (``WorkspaceRefusal, "ironstar_workspace::WorkspaceErrorKind"),
    (``WorkspacePreferencesCommand, "ironstar_workspace::WorkspacePreferencesCommand"),
    (``WorkspacePreferencesEvent, "ironstar_workspace::WorkspacePreferencesEvent"),
    (``WorkspacePreferences, "ironstar_workspace::WorkspacePreferencesState"),
    (``WorkspacePreferences.decide, "ironstar_workspace::workspace_preferences_decider"),
    (``WorkspacePreferences.evolve, "ironstar_workspace::workspace_preferences_decider"),
    (``DashboardCommand, "ironstar_workspace::DashboardCommand"),
    (``DashboardEvent, "ironstar_workspace::DashboardEvent"),
    (``Dashboard, "ironstar_workspace::DashboardState"),
    (``Dashboard.decide, "ironstar_workspace::dashboard_decider"),
    (``Dashboard.evolve, "ironstar_workspace::dashboard_decider"),
    (``DashboardRefusal, "ironstar_workspace::DashboardErrorKind"),
    (``SavedQueryCommand, "ironstar_workspace::SavedQueryCommand"),
    (``SavedQueryEvent, "ironstar_workspace::SavedQueryEvent"),
    (``SavedQuery, "ironstar_workspace::SavedQueryState"),
    (``SavedQuery.decide, "ironstar_workspace::saved_query_decider"),
    (``SavedQuery.evolve, "ironstar_workspace::saved_query_decider"),
    (``SavedQueryRefusal, "ironstar_workspace::SavedQueryErrorKind"),
    (``UserPreferencesCommand, "ironstar_workspace::UserPreferencesCommand"),
    (``UserPreferencesEvent, "ironstar_workspace::UserPreferencesEvent"),
    (``UserPreferences, "ironstar_workspace::UserPreferencesState"),
    (``UserPreferences.decide, "ironstar_workspace::user_preferences_decider"),
    (``UserPreferences.evolve, "ironstar_workspace::user_preferences_decider"),
    (``PreferencesRefusal, "ironstar_workspace::UserPreferencesErrorKind"),
    (``Visibility, "ironstar_workspace::Visibility"),
    (``Theme, "ironstar_workspace::Theme"),
    (``Placement, "ironstar_workspace::ChartPlacement"),
    (``Tab, "ironstar_workspace::TabInfo"),
    (``workspaceNameLongest, "ironstar_workspace::WORKSPACE_NAME_MAX_LENGTH"),
    (``dashboardNameLongest, "ironstar_workspace::DASHBOARD_TITLE_MAX_LENGTH"),
    (``tabNameLongest, "ironstar_workspace::TAB_TITLE_MAX_LENGTH"),
    (``queryNameLongest, "ironstar_workspace::QUERY_NAME_MAX_LENGTH"),
    (``localeLongest, "ironstar_workspace::LOCALE_MAX_LENGTH"),
    (``shortText, "ironstar_core::BoundedString"),
    (``Board, "ironstar_workspace::DashboardState"),
    (``Board.change, "ironstar_workspace::dashboard_decider"),
    (``Board.has, "ironstar_workspace::dashboard_decider"),
    (``Board.hasTab, "ironstar_workspace::dashboard_decider"),
    (``DatasetInfo, "ironstar_analytics::DatasetInfo"),
    (``CatalogCommand, "ironstar_analytics::CatalogCommand"),
    (``CatalogEvent, "ironstar_analytics::CatalogEvent"),
    (``CatalogRefusal, "ironstar_analytics::CatalogErrorKind"),
    (``Catalog, "ironstar_analytics::CatalogState"),
    (``Catalog.decide, "ironstar_analytics::catalog_decider"),
    (``Catalog.evolve, "ironstar_analytics::catalog_decider"),
    (``Question, "ironstar_analytics::QuerySessionStatus"),
    (``QueryCommand, "ironstar_analytics::QuerySessionCommand"),
    (``QueryEvent, "ironstar_analytics::QuerySessionEvent"),
    (``QueryStatus, "ironstar_analytics::QuerySessionStatus"),
    (``QueryRefusal, "ironstar_analytics::QuerySessionErrorKind"),
    (``QuerySession, "ironstar_analytics::QuerySessionState"),
    (``QuerySession.decide, "ironstar_analytics::query_session_decider"),
    (``QuerySession.evolve, "ironstar_analytics::query_session_decider"),
    (``Ended, "ironstar_analytics::QueryHistoryEntry"),
    (``queryHistory, "ironstar_analytics::query_session_view") ]

/-- Names that today's Rust has already. That says nothing about what they do. -/
def realized : List (Lean.Name × String) :=
  [ (``NotIngested, "ironstar_run::NotIngested"), (``NotIngested.again, "ironstar_run::NotIngested::again"), (``Books.usable, "ironstar_run::usable"),
    (``UsesData, "ironstar_run::UsesData"), (``Analysis, "ironstar_run::Analysis"), (``Plan, "ironstar_run::Plan"),
    (``Carried, "ironstar_run::Carried"), (``Step, "ironstar_run::Step"), (``Carried.fresh, "ironstar_run::Carried::fresh"),
    (``Carried.after, "ironstar_run::Carried::after"), (``Plan.next, "ironstar_run::Plan::next"), (``Plan.concluded, "ironstar_run::Plan::concluded"),
    (``Run.goesOn, "ironstar_run::Run::goes_on"), (``RunId, "ironstar_run::RunId"), (``Outcome, "ironstar_run::Outcome"),
    (``RunEvent, "ironstar_run::RunEvent"), (``Run, "ironstar_run::Run"), (``RunCommand, "ironstar_run::RunCommand"),
    (``RunRefusal, "ironstar_run::RunRefusal"), (``Run.evolve, "ironstar_run::Run::evolve"), (``Run.decide, "ironstar_run::Run::decide"),
    (``Run.decider, "ironstar_run::run_decider"), (``Attempted, "ironstar_run::Attempted"),
    (``Kept.find, "ironstar_analytics_infra::Tables::find"), (``Kept.keep, "ironstar_analytics_infra::Tables::keep"),
    (``Worker, "ironstar_analytics_infra::Worker"), (``WorkflowRunner, "ironstar_workflow::Workflows"), (``askedFor, "ironstar_workflow::start_in"),
    (``DataSetId, "ironstar_run::DataSetId"), (``DataRef, "ironstar_run::DataRef"), (``MayBeUsed, "ironstar_run::MayBeUsed"), (``TableRef, "ironstar_run::TableRef"), (``AllowRefusal, "ironstar_run::AllowRefusal"), (``DataRef.tableName, "ironstar_run::DataRef::table_name"),
    (``Allow, "ironstar_run::Allow"), (``Allow.decider, "ironstar_run::allow_decider"), (``Log.usable, "ironstar_run::usable"),
    (``SessionCommand, "ironstar_session::SessionCommand"), (``SessionRefusal, "ironstar_session::SessionErrorKind"),
    (``Decider, "ironstar_core::Decider"),
    (``View, "ironstar_core::View"),
    (``View.replay, "ironstar_core::View::compute_new_state"),
    (``View.resume, "ironstar_core::View::compute_new_state"),
    (``IsFinal, "ironstar_core::IsFinal"),
    (``Scope, "ironstar_session::Scope"), (``Scope.has, "ironstar_session::Scope::has"), (``Tick, "ironstar_session::Tick"), (``Scope.whatItHas, "ironstar_session::what_it_has"), (``KeyCommand, "ironstar_session::KeyCommand"), (``KeyEvent, "ironstar_session::KeyEvent"), (``KeyRefusal, "ironstar_session::KeyRefusal"), (``Key, "ironstar_session::Key"),
    (``Key.evolve, "ironstar_session::key_decider"), (``Key.decide, "ironstar_session::key_decider"), (``keys, "ironstar_session::key_decider"), (``Way, "ironstar_session::Way"), (``Principal, "ironstar_door::Principal"), (``Key.principal, "ironstar_session::Key::principal"),
    (``MayEnter, "ironstar_session::MayEnter"), (``Needs, "ironstar_session::Needs"), (``Principal.may, "ironstar_session::may"), (``KeyCommand.needs, "ironstar_session::KeyCommand::needs"), (``Key.takes, "ironstar_event_store::CameBy"), (``Principal.asksEvery, "ironstar_door::Principal::may_stay"),
    (``Sent, "ironstar_event_store::Sent"), (``Log.before, "ironstar_event_store::EventRepository::decide_once") ]

def planned : List (Lean.Name × String) :=
  [ (``clearCompleted, "ironstar::presentation::todo::clear_completed"), (``QuerySession.onStart, "ironstar_analytics::QuerySessionState::on_start"), (``CatalogCommand.giver, "ironstar_analytics::CatalogCommand::giver"), (``QueryCommand.giver, "ironstar_analytics::QuerySessionCommand::giver"), (``catalogs, "ironstar_analytics::catalogs"), (``querySessions, "ironstar_analytics::query_sessions"),
    (``workspaces, "ironstar_workspace::workspaces"), (``workspacePreferences, "ironstar_workspace::workspace_preferences_area"), (``dashboards, "ironstar_workspace::dashboards"), (``savedQueries, "ironstar_workspace::saved_queries"), (``userPreferences, "ironstar_workspace::user_preferences_area"), (``WorkspacePreferencesCommand.giver, "ironstar_workspace::WorkspacePreferencesCommand::giver"), (``UserPreferencesCommand.giver, "ironstar_workspace::UserPreferencesCommand::giver"),
    (``UserId, "ironstar_core::UserId"),
    (``links, "ironstar_session::links"), (``rights, "ironstar_session::rights"), (``Log.begunBy, "ironstar_core::Log::begun_by"), (``Log.isHis, "ironstar_core::Log::is_his"), (``Log.mayWrite, "ironstar_core::Log::may_write"), (``Log.of, "ironstar_core::Log::of"),
    (``Session.decide, "ironstar_session::SessionCommand::decide"), (``SessionCommand.giver, "ironstar_session::SessionCommand::giver"), (``sessions, "ironstar_session::sessions"),
    (``Area, "ironstar_core::Area"), (``Answer, "ironstar_core::Answer"), (``Area.give, "ironstar_core::Area::give"), (``change, "ironstar_core::change"), (``Area.all, "ironstar_core::Area::all"), (``todos, "ironstar_todo::todos"), (``leftToDo, "ironstar_todo::left_to_do"), (``Actor, "ironstar_core::Actor"), (``CommandId.actor, "ironstar_core::CommandId::actor"),
    (``RunCommand.giver, "ironstar_run::RunCommand::giver"),
    (``Project, "ironstar_analysis::Project"), (``Paper, "ironstar_analysis::Paper"), (``FromProject, "ironstar_analysis::FromProject"), (``How, "ironstar_analysis::How"), (``PaperLink, "ironstar_analysis::PaperLink"), (``LookedUp, "ironstar_analysis::LookedUp"), (``PaperEntry, "ironstar_analysis::PaperEntry"), (``KnownPapers, "ironstar_analysis::KnownPapers"), (``LookedUp.links, "ironstar_analysis::LookedUp::links"), (``lastAnswers, "ironstar_analysis::last_answers"), (``papersOf, "ironstar_analysis::papers_of"),
    (``Broken, "ironstar_run::Broken"),
    (``plain, "ironstar_run::plain"),
    (``NotKnown, "ironstar_run::NotKnown"),
    (``NotKnown.read, "ironstar_run::NotKnown::read"),
    (``Ontology, "ironstar_run::Ontology"),
    (``Found, "ironstar_run::Found"),
    (``Ontology.find, "ironstar_run::Ontology::find"),
    (``Label, "ironstar_run::Label"),
    (``Label.read, "ironstar_run::Label::read"),
    (``Count, "ironstar_run::Count"),
    (``Count.read, "ironstar_run::Count::read"),
    (``Estimate, "ironstar_run::Estimate"),
    (``Estimate.read, "ironstar_run::Estimate::read"),
    (``firstOutOfOrder, "ironstar_run::first_out_of_order"),
    (``Listed, "ironstar_run::Listed"),
    (``Listed.read, "ironstar_run::Listed::read"),
    (``Listed.counts, "ironstar_run::Listed::counts"),
    (``Listed.estimates, "ironstar_run::Listed::estimates"),
    (``Listed.count, "ironstar_run::Listed::count"),
    (``Change, "ironstar_run::Change"),
    (``Conversion, "ironstar_run::Conversion"),
    (``Change.columns, "ironstar_run::Change::columns"),
    (``Change.key, "ironstar_run::Change::key"),
    (``Conversion.leads, "ironstar_run::Conversion::leads"),
    (``Table, "ironstar_run::Table"),
    (``Change.row, "ironstar_run::Change::row"),
    (``Table.renew, "ironstar_run::Table::renew"),
    (``Drawn, "ironstar_run::Drawn"),
    (``TableStore, "ironstar_run::TableStore"), (``DataStore, "ironstar_run::DataStore"),
    (``DataSetId.stream, "ironstar_run::DataSetId::stream"),
    (``Plan.forAnalysis, "ironstar_run::Plan::for_analysis"),
    (``Result, "ironstar_analysis::Result"),
    (``Result.reply, "ironstar_analysis::Result::reply"),
    (``Fit, "ironstar_analysis::Fit"),
    (``Fit.sound, "ironstar_analysis::Fit::sound"),
    (``MisfitCheck, "ironstar_analysis::MisfitCheck"),
    (``Lead, "ironstar_analysis::Lead"),
    (``Findings, "ironstar_analysis::Findings"),
    (``Findings.replies, "ironstar_analysis::Findings::replies"),
    (``Reply, "ironstar_analysis::Reply"),
    (``together, "ironstar_analysis::together"),
    (``question, "ironstar_analysis::question"),
    (``noticed, "ironstar_analysis::noticed"),
    (``Precision, "ironstar_analysis::Precision"), (``Precision.determined, "ironstar_analysis::Precision::determined"),
    (``careful, "ironstar_analysis::careful"),
    (``Procedure, "ironstar_analysis::Procedure"), (``Procedure.refined, "ironstar_analysis::Procedure::refined"),
    (``Compared, "ironstar_analysis::Compared"), (``compared, "ironstar_analysis::compared"),
    (``Comparison, "ironstar_analysis::Comparison"), (``WayOn, "ironstar_analysis::WayOn"),
    (``against, "ironstar_analysis::against"),
    (``Replies, "ironstar_analysis::Replies"),
    (``Replies.row, "ironstar_analysis::Replies::row"),
    (``Row, "ironstar_analysis::Row"),
    (``Row.all, "ironstar_analysis::Row::ALL"),
    (``Row.fits, "ironstar_analysis::Row::fits"),
    (``Row.verdict, "ironstar_analysis::Row::verdict"),
    (``Row.standing, "ironstar_analysis::Row::standing"),
    (``Standing, "ironstar_analysis::Standing"),
    (``Verdict, "ironstar_analysis::Verdict"),
    (``judge, "ironstar_analysis::judge"),
    (``RunId.view, "ironstar_run::RunView"),
    (``File.give, "ironstar_workflow::give"), (``Plan.carry, "ironstar_workflow::carry"),
    (``StreamId, "ironstar_core::StreamId"),
    (``CommandId, "ironstar_core::CommandId"),
    (``Version, "ironstar_core::Version"),
    (``Position, "ironstar_core::Position"),
    (``Life, "ironstar_core::Life"),
    (``Place, "ironstar_core::Place"),
    (``Time, "ironstar_core::Time"),
    (``Decider.replay, "ironstar_core::replay"),
    (``Recorded, "ironstar_core::Recorded"),
    (``Append, "ironstar_core::Append"),
    (``Receipt, "ironstar_core::Receipt"),
    (``Appended, "ironstar_core::Appended"),
    (``ReadAfter, "ironstar_core::ReadAfter"),
    (``Log.StreamRead, "ironstar_core::StreamRead"),
    (``Log.StreamRead.receiptOf, "ironstar_core::StreamRead::receipt_of"),
    (``Decided, "ironstar_core::Decided"),
    (``decideOn, "ironstar_core::decide_on"),
    (``NoAnswer, "ironstar_core::NoAnswer"),
    (``LogStore, "ironstar_core::LogStore"),
    (``Log.append, "ironstar_event_store::EventStore::append"),
    (``Log.read, "ironstar_event_store::EventStore::read"),
    (``Log.after, "ironstar_event_store::EventStore::after"),
    (``Log.last, "ironstar_event_store::EventStore::last"),
    (``Page, "ironstar_core::Page"),
    (``Page.blank, "ironstar_core::Page::blank"),
    (``Page.add, "ironstar_core::Page::add"),
    (``Page.look, "ironstar_core::Page::look"),
    (``Page.newest, "ironstar_core::Page::newest"),
    (``Page.beside, "ironstar_core::Page::beside"),
    (``Interest, "ironstar_core::Interest"),
    (``Interest.covers, "ironstar_core::Interest::covers"),
    (``woken, "ironstar_event_bus::woken"),
    (``Wake, "ironstar_core::Wake"),
    (``Live, "ironstar_core::Live"),
    (``RunId.stream, "ironstar_run::RunId::stream"),
    (``Job, "ironstar_run::Job"),
    (``Asks, "ironstar_core::Asks"),
    (``WorkflowId, "ironstar_core::WorkflowId"),
    (``Next, "ironstar_workflow::Next"),
    (``beforeAttempt, "ironstar_workflow::before_attempt"),
    (``afterAttempt, "ironstar_workflow::after_attempt"),
    (``Then, "ironstar_workflow::Then"),
    (``Appended.then, "ironstar_workflow::after_append"),
    (``startId, "ironstar_workflow::START_ID"),
    (``finishId, "ironstar_workflow::FINISH_ID") ]

private def table : String :=
  "the log as a value; in Rust it is a table in the database, compared by its answers"
private def manifests : String :=
  "describes the crates; compared with Cargo's manifests by the edges that `crates` prints"
private def flow : String := "plays what the functions say, for people and for the pictures"
private def law : String := "stated only for the laws"

def specOnly : List (Lean.Name × String) :=
  [ (``Brought, "a version with the request that added it; the Rust has the event `MayBeUsed` and does not keep the request"), (``Books.empty, "no request and no version; in Rust `Books::default`"),
    (``Deed, flow), (``Course, flow), (``Done, flow), (``Area.play, flow),
    (``isBlank, "Rust's own `char::is_whitespace`"), (``trimBlanks, "Rust's own `str::trim`"),
    (``Act, flow), (``Act.actor, flow), (``Flow, flow), (``Moment, flow), (``Played, flow), (``Moment.play, flow), (``Flow.play, flow),
    (``Principal.withWhatItHas, "the door puts what `Scope.whatItHas` gives into the principal where the key comes in"),
    (``KeyMoment, "what happens to one key, as a value"), (``writtenBy, "what the order in the log comes to; the Rust reads the key again in the step that writes"), (``endAll, "the program does it with one event for each key, by the command that ends sessions"),
    (``Kept, "the kept tables as a value; in Rust they are in the store of tables"),
    (``Plan.attempt, "one attempt with the store as a value; the Rust asks and awaits, and is compared by its answers"),
    (``Going, "all that lasts, as one value"),
    (``Crate, manifests), (``Layer, manifests), (``Crate.all, manifests), (``Crate.name, manifests),
    (``Crate.layer, manifests), (``Crate.uses, manifests), (``Crate.rank, manifests),
    (``Crate.builtAgain, manifests), (``Crate.edgeLines, manifests), (``Crate.today, manifests), (``Crate.edgeLinesToday, manifests),
    (``Crate.Present, manifests), (``Crate.Present.name, manifests), (``Crate.Present.layer, manifests), (``Crate.Present.rank, manifests),
    (``Log, table), (``Log.lastPosition, table), (``Log.ofStream, table),
    (``Log.versionOf, table), (``Log.run, table), (``File, table), (``File.append, "`Log.append` as the store does it, with the workflows; the Rust has the one `append`"), (``Log.isClosed, table), (``Log.record, table),
    (``Happens, law), (``Happens.isStep, law), (``Run.given, law), (``Plan.happen, law), (``Run.breakOff, law), (``Plan.stepsLeft, law),
    (``Before, "what `Log.before` answers; the Rust gives the events and their stream in `Unsaved`, or `GiveError::Another`"),
    (``Log.Ordered, law), (``Log.Counted, law), (``Log.appendAll, law), (``Page.Right, law), (``File.appendAll, law), (``File.Complete, law),
    (``afterAttempt.ifNotMade, "a step inside `afterAttempt`") ]

open Lean in
/-- Types and functions a person wrote in this project, without the laws. -/
def authored : CoreM (List Name) := do
  let env ← getEnv
  let mut out := []
  for (n, c) in env.constants.map₁.toList do
    let some i := env.getModuleIdxFor? n | continue
    let m := env.header.moduleNames[i.toNat]!
    unless [`Ironstar.Names, `Ironstar.Decider, `Ironstar.Log, `Ironstar.Laws,
        `Ironstar.Run, `Ironstar.Workflow, `Ironstar.Feed, `Ironstar.Path, `Ironstar.Verdict, `Ironstar.Compare, `Ironstar.Known, `Ironstar.Data, `Ironstar.Layouts, `Ironstar.Papers, `Ironstar.Flow, `Ironstar.Area, `Ironstar.Todo, `Ironstar.Session, `Ironstar.People, `Ironstar.Door, `Ironstar.Keys, `Ironstar.Workspace, `Ironstar.Analytics, `Ironstar.Ingestion, `Ironstar.CrateGraph].contains m do continue
    if n.isInternalDetail || isAuxRecursor env n || isNoConfusion env n || Meta.isInstanceCore env n then continue
    if (`Ironstar.Tried).isPrefixOf n || (`Ironstar.TriedRun).isPrefixOf n then continue
    -- what Lean or `deriving` made
    if (← findDeclarationRanges? n).isNone then continue
    if n.components.any (·.toString.startsWith "inst") then continue
    match c with
    | .inductInfo _ => out := n :: out
    | .defnInfo _ =>
      if env.isProjectionFn n || (Meta.Match.Extension.getMatcherInfo? env n).isSome || isPrivateName n then continue
      out := n :: out
    | _ => continue
  return out

open Lean in
run_meta do
  let listed := (inForce ++ realized ++ planned ++ specOnly).map (·.1)
  let wrote ← authored
  let missing := wrote.filter (!listed.contains ·)
  let strange := listed.filter (!wrote.contains ·)
  let twice := listed.filter fun n => listed.count n > 1
  unless missing.isEmpty do throwError "in no list: {missing}"
  unless strange.isEmpty do throwError "listed, but no declaration of this project: {strange}"
  unless twice.isEmpty do throwError "in two lists: {twice}"
  for (n, p) in inForce ++ realized ++ planned do
    unless Crate.all.any fun c => (c.name.replace "-" "_" ++ "::").isPrefixOf p do
      throwError "{n}: no such crate: {p}"
  if wrote.isEmpty then throwError "nothing was compared"

end Ironstar
