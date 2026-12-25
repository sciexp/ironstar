//! `/runs`: computations that go on when the page is closed.
//!
//! - `GET /runs`: the runs of a person, and a form to ask for one
//! - `POST /runs/api`, `POST /runs/api/{run}/cancel`
//! - `GET /runs/api/feed`: the list of an open page, whole each time something has changed

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::sse::Event;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use hypertext::prelude::*;
use ironstar_door::{ForGuest, Guest, Mine};
use ironstar_run::{Analysis, DataRef, DataSetId, Outcome, Run, RunId, RunRefusal};
use serde::Deserialize;

use super::datastar_bridge::render_patch_elements_with_selector;
use super::layout::page;
use crate::application::data::usable_data;
use crate::application::runs::{Answer, LONGEST, Question, Runs, RunsError, Shown, kept_as};
use crate::infrastructure::assets::AssetManifest;
use crate::infrastructure::key_expr::aggregate_type_pattern;
use crate::infrastructure::sse_stream::{follow, notices};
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
            Self::Refused(_) => StatusCode::CONFLICT,
            Self::NoMore => StatusCode::UNAUTHORIZED,
            Self::Log(error) => {
                tracing::error!(%error, "Could not read or write a run");
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
        };
        (status, self.to_string()).into_response()
    }
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/", get(runs_page))
        .route("/api", post(request))
        .route("/api/{run}/cancel", post(cancel))
        .route("/api/feed", get(feed))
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
                    p { "No data may be used yet, so nothing can be computed. " a href="/data" { "Data" } }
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
                @if runs.fit.is_some() && !usable.is_empty() {
                    form class="cluster" "data-on:submit__prevent"="@post('/runs/api', {payload: {data: $data, until: $until}, requestCancellation: 'disabled'})" {
                        label {
                            "Fit the predator-prey equations to the same data, up to the year "
                            input type="number" min="1800" max="2000" value="1916" "data-bind:until";
                        }
                        button class="button filled" type="submit" { "Start the fit" }
                    }
                }
                (list(&all))
            }
        }
    };
    Ok(page(&assets, content))
}

fn named(data: &DataRef) -> String {
    format!("{}, version {}", data.data.0, data.version)
}

fn list(all: &[Shown]) -> impl Renderable {
    maud! {
        ul id="runs" class="stack" {
            @for shown in all.iter().rev() {
                li class="cluster" {
                    span { (named(&shown.input.data)) }
                    @if let Question::Fit { until, .. } = &shown.input.question {
                        span { (format!("fitted up to {until}")) }
                    }
                    span { (state_of(shown)) }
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
        Run::Ended(Outcome::Finished(Answer::Fitted { draws, wrong_steps })) => format!(
            "{draws} draws, {wrong_steps} wrong steps, table {}",
            kept_as(&shown.run)
        ),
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
    Fit { until: u32 },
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
        Asking::Fit { until } if runs.fit.is_some() => Some(Question::Fit { until, seed: 1 }),
        _ => None,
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
    let bus = runs
        .event_bus
        .as_ref()
        .ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let subscriber = bus
        .session()
        .declare_subscriber(aggregate_type_pattern("Run"))
        .await
        .map_err(|error| {
            tracing::warn!(%error, "Could not listen for runs");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;
    // Before the first event of any log, so that an empty list is sent too.
    follow(notices(vec![subscriber]), -1, move |known| {
        let (runs, guest) = (runs.clone(), guest.clone());
        async move { guest.still(list_since(runs, known)).await }
    })
    .await
    .map_err(|error| {
        tracing::warn!(%error, "Could not read the runs for a page");
        StatusCode::INTERNAL_SERVER_ERROR
    })
}

async fn list_since(runs: Runs, known: i64) -> Result<(i64, Vec<Event>), RunsError> {
    let (all, last) = runs.all().await?;
    if last == known {
        return Ok((known, Vec::new()));
    }
    let id = (last > 0).then(|| last.to_string());
    let changed = render_patch_elements_with_selector(list(&all), "#runs", id.as_deref());
    Ok((last, vec![changed]))
}
