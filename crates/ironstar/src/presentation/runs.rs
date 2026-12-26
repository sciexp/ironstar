//! `/runs`: computations that go on when the page is closed.
//!
//! - `GET /runs`: the runs of a person, and a form to ask for one
//! - `GET /runs/{run}`: the table that a run has computed
//! - `POST /runs/api`, `POST /runs/api/{run}/cancel`
//! - `GET /runs/api/feed`: the list of an open page, whole each time something has changed

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::sse::Event;
use axum::response::{IntoResponse, Response};
use hypertext::prelude::*;
use ironstar_door::Verb::Post;
use ironstar_door::{ForGuest, Guest, List, Mine};
use ironstar_live::{NOTHING_SENT, patch_at};
use ironstar_run::{Analysis, DataRef, DataSetId, Outcome, Run, RunId, RunRefusal};
use serde::Deserialize;

use super::layout::page;
use super::live::live;
use crate::application::data::usable_data;
use crate::application::runs::{
    Answer, Computed, LONGEST, Question, Runs, RunsError, Shown, kept_as,
};
use crate::infrastructure::analytics::Rows;
use crate::infrastructure::assets::AssetManifest;
use crate::presentation::rights::{COMPUTE, READ};
use crate::state::AppState;

impl ForGuest for Runs {
    fn of(self, guest: &Guest) -> Self {
        self.of(guest.actor())
    }
}

impl IntoResponse for RunsError {
    fn into_response(self) -> Response {
        let status = match &self {
            Self::Refused(RunRefusal::NoSuchRun) => StatusCode::NOT_FOUND,
            Self::Refused(_) | Self::NoWorker => StatusCode::CONFLICT,
            Self::NoMore => StatusCode::UNAUTHORIZED,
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
    let content = maud! {
        main class="center stack" {
            h1 { "Runs" }
            p { "A run goes on when this page is closed, and also when the program is started again." }
            div class="card stack" "data-init"="@get('/runs/api/feed',{requestCancellation:'disabled'})" {
                @if usable.is_empty() {
                    p { "No data may be used yet, so no run can start. " a href="/data" { "Data" } }
                } @else {
                    form class="cluster" "data-on:submit__prevent"="@post('/runs/api', {payload: {data: $data, seconds: $seconds}, requestCancellation: 'disabled'})" {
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
                    }
                }
                @if runs.worker.is_none() {
                    p { "No worker is configured, so nothing can be computed. The setting " code { "IRONSTAR_WORKER" } " names the program that computes." }
                } @else if !usable.is_empty() {
                    form class="cluster" "data-on:submit__prevent"="@post('/runs/api', {payload: {data: $data, question: 'compute'}, requestCancellation: 'disabled'})" {
                        span { "Give the same data to the worker" }
                        button class="button filled" type="submit" { "Compute" }
                    }
                }
                (shown(&all))
            }
        }
    };
    Ok(page(&assets, content))
}

async fn computed_page(
    Mine(runs): Mine<Runs>,
    State(assets): State<AssetManifest>,
    Path(run): Path<String>,
) -> Result<Response, RunsError> {
    let run = RunId(run);
    let computed = runs.computed(&run).await?;
    let Computed { input, rows, first } = computed.ok_or(RunRefusal::NoSuchRun)?;
    let content = maud! {
        main class="center stack" {
            h1 { "What the worker has brought" }
            p { "Computed from " (named(&input.data)) ". It is kept as the table " code { (kept_as(&run)) } "." }
            @if let Some(first) = &first {
                @if u64::try_from(first.rows.len()) == Ok(rows) {
                    p { "All " (rows) " rows:" }
                } @else {
                    p { "The first " (first.rows.len()) " of " (rows) " rows:" }
                }
                (table(first))
            } @else {
                p { "The table cannot be read. Without it, ask for the run again." }
            }
            p { a href="/runs" { "All runs" } }
        }
    };
    Ok(page(&assets, content))
}

fn table(rows: &Rows) -> impl Renderable {
    maud! {
        table {
            thead { tr { @for column in &rows.columns { th { (column) } } } }
            tbody {
                @for row in &rows.rows {
                    tr { @for cell in row { td { (words(cell)) } } }
                }
            }
        }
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
            @for shown in all.iter().rev() {
                li class="cluster" {
                    span { (named(&shown.input.data)) }
                    @if shown.input.question == Question::Compute {
                        span { "computed by the worker" }
                    }
                    span { (state_of(shown)) }
                    @if let Run::Ended(Outcome::Finished(Answer::Computed { .. })) = &shown.state {
                        a href=(format!("/runs/{}", shown.run.0)) { "Look at it" }
                    }
                    @if let Run::Waiting { cancel_asked: false, .. } | Run::Running { cancel_asked: false, .. } = &shown.state {
                        button class="button outlined" type="button"
                            "data-on:click"=(format!("@post('/runs/api/{}/cancel')", shown.run.0)) { "Stop" }
                    }
                }
            }
        }
    }
}

fn state_of(shown: &Shown) -> String {
    match &shown.state {
        Run::Absent => String::new(),
        Run::Waiting { cancel_asked, .. } | Run::Running { cancel_asked, .. } if *cancel_asked => {
            "stops after this attempt".to_owned()
        }
        Run::Waiting { .. } => "waits for its start".to_owned(),
        Run::Running { .. } => "runs".to_owned(),
        Run::Ended(Outcome::Finished(Answer::Counted { rows })) => format!("{rows} rows"),
        Run::Ended(Outcome::Finished(Answer::Computed { rows })) => {
            format!("a table with {rows} rows")
        }
        Run::Ended(Outcome::Failed(why)) => format!("failed: {why}"),
        Run::Ended(Outcome::Cancelled) => "stopped".to_owned(),
    }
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

async fn request(Mine(runs): Mine<Runs>, Json(asked): Json<Asked>) -> Result<Response, RunsError> {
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
    let run = runs.request(Analysis { data, question }).await?;
    Ok((StatusCode::ACCEPTED, Json(serde_json::json!({ "id": run }))).into_response())
}

async fn cancel(Mine(runs): Mine<Runs>, Path(run): Path<String>) -> Result<StatusCode, RunsError> {
    runs.ask_cancel(&RunId(run)).await?;
    Ok(StatusCode::ACCEPTED)
}

async fn feed(guest: Guest, Mine(runs): Mine<Runs>) -> Result<impl IntoResponse, StatusCode> {
    let bus = runs.event_bus.clone();
    live(
        guest,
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
