//! `/runs`: computations that go on when the page is closed.
//!
//! - `GET /runs`: the runs of a person, and a form to ask for one
//! - `GET /runs/{run}`: the table that a run has computed
//! - `POST /runs/api`, `POST /runs/api/{run}/cancel`
//! - `GET /runs/api/feed`: the list of an open page, whole each time something has changed

use std::collections::HashMap;

use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::sse::Event;
use axum::response::{IntoResponse, Response};
use hypertext::prelude::*;
use ironstar_door::Verb::Post;
use ironstar_door::{ForPrincipal, List, Mine, Principal};
use ironstar_live::{NOTHING_SENT, patch_at};
use ironstar_run::{Analysis, DataRef, DataSetId, Outcome, Run, RunId, RunRefusal};
use serde::Deserialize;

use super::components::loading_spinner;
use super::layout::{keep, page};
use super::live::live;
use super::once::{Keyed, Once};
use crate::application::data::usable_data;
use crate::application::runs::{
    Answer, By, Computed, LONGEST, Question, Runs, RunsError, Says, Shown, State as RunState,
    kept_as,
};
use crate::infrastructure::assets::AssetManifest;
use crate::presentation::rights::{COMPUTE, READ};
use crate::state::AppState;
use ironstar_analytics_infra::Rows;

impl ForPrincipal for Runs {
    fn of(self, principal: &Principal) -> Self {
        self.of(principal.actor())
    }
}

impl IntoResponse for RunsError {
    fn into_response(self) -> Response {
        self.told();
        let status = match &self {
            Self::Refused(RunRefusal::NoSuchRun) => StatusCode::NOT_FOUND,
            Self::Refused(_) | Self::NoWorker => StatusCode::CONFLICT,
            Self::NoMore => StatusCode::UNAUTHORIZED,
            Self::KeyReused => StatusCode::PRECONDITION_FAILED,
            Self::Log(error) => {
                tracing::error!(%error, "Could not read or write a run");
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
        };
        (status, self.to_string()).into_response()
    }
}

pub fn list() -> List<AppState> {
    List::default()
        .page("/", runs_page)
        .page("/{run}", computed_page)
        .read("/api/feed", READ, feed)
        .command("run request", Post, "/api", COMPUTE, request)
        .command("run cancel", Post, "/api/{run}/cancel", COMPUTE, cancel)
}

async fn runs_page(
    Mine(runs): Mine<Runs>,
    State(assets): State<AssetManifest>,
) -> Result<Response, RunsError> {
    let mut usable = usable_data(&runs.data).await?;
    usable.reverse();
    let (all, _) = runs.all().await?;
    // Each form sends its request under an idempotency key: sent again, it asks for one run.
    let (start, hand) = (Keyed::new("_started"), Keyed::new("_handed"));
    let content = maud! {
        main class="center stack" {
            h1 { "Runs" }
            p { "A run goes on when this page is closed, and also when the program is started again." }
            div class="stack" "data-init"=(keep("/runs/api/feed")) {
                @if usable.is_empty() {
                    p { "No data may be used yet, so no run can start. " a href="/data" { "Data" } }
                } @else {
                    form class="cluster" "data-signals"=(format!("{{{}}}", start.signal())) "data-on:submit__prevent"=(format!("({}, @post('/runs/api', {{payload: {{data: $data, seconds: $seconds}}, {}, requestCancellation: 'disabled'}}))", start.next("$data + ' ' + $seconds"), start.header())) "data-on:datastar-fetch"=(start.heard("true")) "data-indicator"="starting" {
                        label {
                            "Count the rows of "
                            select "data-bind:data" {
                                @for (name, _) in &usable {
                                    option value=(format!("{}@{}", name.data.0, name.version)) { (named(name)) }
                                }
                            }
                        }
                        label {
                            "in seconds: "
                            input type="number" min="0" max=(LONGEST) value="20" "data-bind:seconds";
                        }
                        button class="button filled" type="submit" { "Start" }
                        (loading_spinner("starting"))
                    }
                }
                @if runs.worker.is_none() {
                    p { "Without a worker, ironstar only counts rows. To compute anything else, name the program that does it in the setting " code { "IRONSTAR_WORKER" } "." }
                } @else if !usable.is_empty() {
                    form class="cluster" "data-signals"=(format!("{{{}}}", hand.signal())) "data-on:submit__prevent"=(format!("({}, @post('/runs/api', {{payload: {{data: $data, question: 'compute'}}, {}, requestCancellation: 'disabled'}}))", hand.next("$data"), hand.header())) "data-on:datastar-fetch"=(hand.heard("true")) "data-indicator"="handing" {
                        span { "Give the same data to the worker" }
                        button class="button filled" type="submit" { "Compute" }
                        (loading_spinner("handing"))
                    }
                }
                (shown(&all))
            }
        }
    };
    Ok(page(&assets, "Runs", content))
}

async fn computed_page(
    Mine(runs): Mine<Runs>,
    State(assets): State<AssetManifest>,
    Path(run): Path<String>,
) -> Result<Response, RunsError> {
    let run = RunId(run);
    let computed = runs.computed(&run).await?;
    let Computed {
        input,
        rows,
        by,
        some,
        units,
    } = computed.ok_or(RunRefusal::NoSuchRun)?;
    let content = maud! {
        main class="center stack" {
            h1 { "What the worker has brought" }
            p { "Computed from " (named(&input.data)) ". It is kept as the table " code { (kept_as(&run)) } "." }
            @if let Some(some) = &some {
                @if u64::try_from(some.rows.len()) == Ok(rows) {
                    p { "The whole table, " (counted(rows)) ":" }
                } @else {
                    p { (some.rows.len()) " of " (counted(rows)) ", in no particular order:" }
                }
                (table(some, &units))
            } @else {
                p { "The table cannot be read. Without it, ask for the run again." }
            }
            (computed_by(&by))
            p { a href="/runs" { "All runs" } }
        }
    };
    Ok(page(&assets, "What the worker has brought", content))
}

/// What the worker says is its own word. The checksum is what ironstar has seen.
fn computed_by(By { checksum, says }: &By) -> impl Renderable {
    maud! {
        section class="stack" {
            h2 { "What computed it" }
            p {
                @match says {
                    Some(Says { name, version: Some(version) }) => { "The worker calls itself " (name) ", version " (version) "." }
                    Some(Says { name, version: None }) => { "The worker calls itself " (name) ". It gave no version." }
                    None => { "The worker did not say its name." }
                }
            }
            p { "SHA-256 of the started file: " code { (checksum) } }
            p { "The checksum covers this file alone, not what it loads." }
        }
    }
}

pub(super) fn table(rows: &Rows, units: &HashMap<String, String>) -> impl Renderable {
    // By the kind of the values, and not by how they look: a code of digits is no number.
    let is_number: Vec<bool> = (0..rows.columns.len())
        .map(|place| {
            let mut known = rows.rows.iter().filter_map(|row| row.get(place));
            known.all(|cell| cell.is_number() || cell.is_null())
        })
        .collect();
    let class = move |place: usize| {
        is_number
            .get(place)
            .is_some_and(|is| *is)
            .then_some("number")
    };
    maud! {
        div class="wide" role="region" aria-label="Table" tabindex="0" { table {
            thead {
                tr {
                    @for (place, column) in rows.columns.iter().enumerate() {
                        th class=[class(place)] {
                            (column)
                            @if let Some(unit) = units.get(column) { " " span class="text-2" { "(" (unit) ")" } }
                        }
                    }
                }
            }
            tbody {
                @for row in &rows.rows {
                    tr { @for (place, cell) in row.iter().enumerate() { td class=[class(place)] { (words(cell)) } } }
                }
            }
        } }
    }
}

/// A missing value is an empty place.
fn words(cell: &serde_json::Value) -> String {
    match cell {
        serde_json::Value::Null => String::new(),
        serde_json::Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn named(data: &DataRef) -> String {
    format!("{}, version {}", data.data.0, data.version)
}

fn shown(all: &[Shown]) -> impl Renderable {
    maud! {
        ul id="runs" class="stack" {
            @if all.iter().all(|shown| drawn(&shown.state).is_none()) {
                li { "No run yet." }
            }
            @for (shown, drawn) in all.iter().rev().filter_map(|shown| Some((shown, drawn(&shown.state)?))) {
                li class="cluster" {
                    span { (named(&shown.input.data)) }
                    @match shown.input.question {
                        Question::Count { .. } => {}
                        Question::Compute => { span { "computed by the worker" } }
                    }
                    span class=[drawn.has_failed.then_some("failed")] { (drawn.says) }
                    @match drawn.offers {
                        Offer::Nothing => {}
                        Offer::Stop => {
                            button class="button outlined" type="button"
                                "data-indicator"=(format!("stopping_{}", shown.run.0))
                                "data-on:click"=(format!("@post('/runs/api/{}/cancel')", shown.run.0)) { "Stop" }
                            (loading_spinner(&format!("stopping_{}", shown.run.0)))
                        }
                        Offer::Table => { a href=(format!("/runs/{}", shown.run.0)) { "Look at it" } }
                    }
                }
            }
        }
    }
}

/// What a run shows of itself, and what can be done with it.
struct Drawn {
    says: String,
    has_failed: bool,
    offers: Offer,
}

enum Offer {
    Nothing,
    Stop,
    Table,
}

fn counted(rows: u64) -> String {
    let plural = if rows == 1 { "" } else { "s" };
    format!("{rows} row{plural}")
}

/// Every state by its name, so that a new one does not compile before it has a form here.
fn drawn(state: &RunState) -> Option<Drawn> {
    let (says, offers) = match state {
        Run::Absent => return None,
        Run::Waiting {
            cancel_asked: true, ..
        }
        | Run::Running {
            cancel_asked: true, ..
        } => ("stops after this attempt".to_owned(), Offer::Nothing),
        Run::Waiting {
            cancel_asked: false,
            ..
        } => ("waits for its start".to_owned(), Offer::Stop),
        Run::Running {
            cancel_asked: false,
            ..
        } => ("runs".to_owned(), Offer::Stop),
        Run::Ended(Outcome::Finished(Answer::Counted { rows })) => (counted(*rows), Offer::Nothing),
        Run::Ended(Outcome::Finished(Answer::Computed { rows, .. })) => {
            (format!("a table with {}", counted(*rows)), Offer::Table)
        }
        Run::Ended(Outcome::Failed(why)) => (format!("failed: {why}"), Offer::Nothing),
        Run::Ended(Outcome::Canceled) => ("stopped".to_owned(), Offer::Nothing),
    };
    let has_failed = matches!(state, Run::Ended(Outcome::Failed(_)));
    Some(Drawn {
        says,
        has_failed,
        offers,
    })
}

#[derive(Deserialize)]
struct Asked {
    /// The name of a data set and its version, as `name@1`.
    data: String,
    #[serde(flatten)]
    question: Asking,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Asking {
    Count { seconds: u32 },
    Of { question: Named },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Named {
    Compute,
}

async fn request(
    Mine(runs): Mine<Runs>,
    Once(sent, Json(asked)): Once<Json<Asked>>,
) -> Result<Response, RunsError> {
    let data = asked.data.rsplit_once('@').and_then(|(name, version)| {
        Some(DataRef {
            data: DataSetId(name.to_owned()),
            version: version.parse().ok()?,
        })
    });
    let question = match asked.question {
        Asking::Count { seconds } if seconds <= LONGEST => Some(Question::Count { seconds }),
        Asking::Count { .. } => None,
        Asking::Of {
            question: Named::Compute,
        } => Some(Question::Compute),
    };
    let (Some(data), Some(question)) = (data, question) else {
        return Ok(StatusCode::UNPROCESSABLE_ENTITY.into_response());
    };
    let asked = Analysis { data, question };
    let run = runs.request(asked, sent.as_ref()).await?;
    Ok((StatusCode::ACCEPTED, Json(serde_json::json!({ "id": run }))).into_response())
}

async fn cancel(
    Mine(runs): Mine<Runs>,
    Path(run): Path<String>,
    Once(sent, _): Once<Bytes>,
) -> Result<StatusCode, RunsError> {
    runs.ask_cancel(&RunId(run), sent.as_ref()).await?;
    Ok(StatusCode::ACCEPTED)
}

async fn feed(
    principal: Principal,
    Mine(runs): Mine<Runs>,
) -> Result<impl IntoResponse, StatusCode> {
    let bus = runs.event_bus.clone();
    live(
        principal,
        bus.as_deref(),
        &["Run"],
        NOTHING_SENT,
        move |known| list_since(runs.clone(), known),
    )
    .await
}

async fn list_since(runs: Runs, known: i64) -> Result<(i64, Vec<Event>), RunsError> {
    let (all, last) = runs.all().await?;
    if last == known {
        return Ok((known, Vec::new()));
    }
    Ok((last, vec![patch_at(shown(&all), last)]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_worker_says_is_shown_as_its_own_word_and_as_text() {
        let says = |name: &str, version: Option<&str>| {
            Some(Says {
                name: name.into(),
                version: version.map(Into::into),
            })
        };
        for (says, words) in [
            (
                says("mean", Some("1.4")),
                "calls itself mean, version 1.4.<",
            ),
            (
                says("mean", None),
                "calls itself mean. It gave no version.<",
            ),
            (says("<b>", None), "calls itself &lt;b&gt;. "),
            (None, "The worker did not say its name.<"),
        ] {
            let checksum = "9eb1eb22".to_owned();
            let page = computed_by(&By { checksum, says }).render().into_inner();
            assert!(page.contains(words), "{page}");
            assert!(page.contains("<code>9eb1eb22</code>"), "{page}");
        }
    }
}
