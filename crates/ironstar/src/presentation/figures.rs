//! What the pages of figures share, `/dashboard` and those below it: how they find their dataset,
//! what stands around the figures, and how numbers and names are written there.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::sse::Event;
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use datastar::prelude::ExecuteScript;
use hypertext::Raw;
use hypertext::prelude::*;
use ironstar_analytics_infra::Readable;
use ironstar_door::Principal;
use ironstar_live::{NOTHING_SENT, patch};
use ironstar_run::{Ingest, MayBeUsed, UsesData};

use super::components::escaped;
use super::layout::{keep, page};
use super::live::live;
use super::plot::{grouped, stroke};
use crate::application::algae_pairs::ALGAE_PAIRS;
use crate::application::chemostat::CHEMOSTAT;
use crate::application::data::{readable, usable_data};
use crate::application::disturbances::DISTURBANCES;
use crate::application::ingestion::{ATTEMPTS, Arrival, IngestionError, Ingestions};
use crate::infrastructure::assets::AssetManifest;

/// The pages, each with its dataset and the words of a link to it.
const PAGES: [(&str, &str, &str); 3] = [
    (
        "/dashboard",
        CHEMOSTAT,
        "predator and prey in ten chemostats",
    ),
    (
        "/dashboard/pairs",
        ALGAE_PAIRS,
        "eight green algae, alone and in pairs",
    ),
    (
        "/dashboard/disturbed",
        DISTURBANCES,
        "bacteria and their predator under disturbance",
    ),
];

/// Leads from one of the pages to the others.
pub(super) fn others(here: &str) -> impl Renderable {
    let others: Vec<_> = PAGES.iter().filter(|(path, ..)| *path != here).collect();
    maud! {
        p {
            "The other datasets that come with ironstar: "
            @for (place, (path, _, words)) in others.iter().enumerate() {
                @if place > 0 { " and " }
                a href=(path) { (words) }
            }
            "."
        }
    }
}

/// The newest version of a dataset, whose table is there.
pub(super) struct There {
    pub version: u64,
    pub may: Readable,
    pub what: MayBeUsed,
    /// When it came into the log.
    pub at: Option<DateTime<Utc>>,
}

/// The newest version of a dataset, if there is one with a table.
pub(super) async fn newest(
    ingestions: &Ingestions,
    data: &str,
) -> Result<Option<There>, StatusCode> {
    let log = &ingestions.data;
    let failed = |error| {
        tracing::error!(%error, "Could not read which data may be used");
        StatusCode::INTERNAL_SERVER_ERROR
    };
    let mut usable = usable_data(log).await.map_err(failed)?.into_iter();
    let newest = usable.rfind(|(name, _)| name.data.0 == data);
    let (Some(tables), Some((name, what))) = (&ingestions.tables, newest) else {
        return Ok(None);
    };
    // Without it a new version is brought in, and until then the page is as without data.
    if matches!(tables.find(&what.table.name).await, Ok(None)) {
        return Ok(None);
    }
    let noted = log.noted("Data", data).await.map_err(failed)?;
    let place = usize::try_from(name.version - 1).ok();
    Ok(Some(There {
        version: name.version,
        may: readable(tables, log).await.map_err(failed)?,
        what,
        at: place.and_then(|place| Some(noted.get(place)?.at)),
    }))
}

/// One of the pages, with the script that draws its figures. `drawn` is what stands below the heading
/// when the dataset is there.
pub(super) async fn board<Drawn>(
    assets: &AssetManifest,
    ingestions: &Ingestions,
    [data, title, heading]: [&str; 3],
    drawn: impl FnOnce(There) -> Drawn,
) -> Result<Response, StatusCode>
where
    Drawn: Future<Output = Result<Raw<String>, String>>,
{
    let newest = newest(ingestions, data).await?;
    let version = newest.as_ref().map_or(0, |there| there.version);
    let (_, arrival) = arrival(ingestions, data).await?;
    // Once it is there and nothing goes on, nothing changes until the program starts again.
    let is_settled = version > 0 && arrival.is_none();
    let feed = (!is_settled).then(|| keep(&format!("/dashboard/arriving/{data}/{version}")));
    let is_there = newest.is_some();
    let drawn = match newest {
        Some(there) => Some(drawn(there).await.map_err(|why| {
            tracing::error!(error = %why, title, "Could not draw the page");
            StatusCode::INTERNAL_SERVER_ERROR
        })?),
        None => None,
    };
    let components = format!("/static/{}", assets.resolve("bundle.js"));
    let here = PAGES.iter().find(|(_, of, _)| *of == data);
    let content = maud! {
        main class="center stack broad" {
            h1 { (heading) }
            @if feed.is_some() {
                div "data-init"=[&feed] { (arriving(data, is_there, arrival.as_ref())) }
            }
            @if let Some(drawn) = &drawn {
                (drawn)
            } @else if let Some((path, ..)) = here {
                (others(path))
            }
        }
        script defer type="module" src=(components) {}
    };
    Ok(page(assets, title, content))
}

async fn arrival(
    ingestions: &Ingestions,
    data: &str,
) -> Result<(i64, Option<Arrival>), StatusCode> {
    ingestions.arrival(data).await.map_err(|error| {
        tracing::error!(%error, "Could not read what became of a dataset");
        StatusCode::INTERNAL_SERVER_ERROR
    })
}

/// The line above the figures: what goes on with the dataset, or that it could not be brought in.
/// Without figures and without either, it says what brings them.
fn arriving(data: &str, is_there: bool, arrival: Option<&Arrival>) -> impl Renderable {
    let data = data.to_owned();
    let words = match arrival {
        Some(Arrival::GoesOn { attempt, since }) => {
            let attempt = attempt.map_or_else(String::new, |attempt| {
                format!(", attempt {attempt} of {ATTEMPTS}")
            });
            Some((
                format!("is being brought in{attempt}, since {}.", time(since)),
                false,
            ))
        }
        Some(Arrival::Failed { why, at }) => Some((
            format!("could not be brought in ({}): {why}.", time(at)),
            true,
        )),
        None => None,
    };
    maud! {
        div id="arriving" class="stack" role="status" {
            @match &words {
                Some((words, has_failed)) => {
                    p {
                        "The dataset " code { (data) } " "
                        span class=[has_failed.then_some("failed")] { (words) }
                    }
                    @if !is_there && !has_failed { p { "The figures appear here when it is there." } }
                    @if *has_failed { p { "The next start of ironstar tries it again." } }
                }
                None if !is_there => {
                    p {
                        "The dataset of this page is not there. " code { "ironstar --local" }
                        " brings it in when it starts, and with sign-in the setting "
                        code { "IRONSTAR_BUNDLED_DATASETS" } " does."
                    }
                }
                None => {}
            }
        }
    }
}

fn time(at: &DateTime<Utc>) -> String {
    at.format("%Y-%m-%d %H:%M UTC").to_string()
}

/// `GET /dashboard/arriving/{data}/{version}`: the line of an open page. `version` is the one whose
/// figures the page shows, or 0. When there is another one, the page is loaded anew.
pub(super) async fn feed(
    principal: Principal,
    State(ingestions): State<Ingestions>,
    Path((data, shown)): Path<(String, u64)>,
) -> Result<impl IntoResponse, StatusCode> {
    let bus = ingestions.event_bus.clone();
    let kinds = [Ingest::KIND];
    live(
        principal,
        bus.as_deref(),
        &kinds,
        NOTHING_SENT,
        move |known| Box::pin(line_since(ingestions.clone(), data.clone(), shown, known)),
    )
    .await
}

async fn line_since(
    ingestions: Ingestions,
    data: String,
    shown: u64,
    known: i64,
) -> Result<(i64, Vec<Event>), IngestionError> {
    let (now, arrival) = ingestions.arrival(&data).await?;
    if now == known {
        return Ok((known, Vec::new()));
    }
    let newest = newest(&ingestions, &data).await;
    // When that cannot be read, the page stays as it is.
    let version = newest.map_or(shown, |there| there.map_or(0, |there| there.version));
    let event = if version != shown {
        ExecuteScript::new("window.location.reload()").into()
    } else {
        patch(arriving(&data, version > 0, arrival.as_ref()))
    };
    Ok((now, vec![event]))
}

/// When the version that a page shows was brought in. Which program has read it stands below, among
/// what is known of its files.
pub(super) fn brought_in(at: Option<DateTime<Utc>>) -> impl Renderable {
    maud! {
        @if let Some(at) = &at { p { "Brought in: " (time(at)) "." } }
    }
}

pub(super) fn query(sql: &str) -> impl Renderable {
    maud! {
        details { summary { "SQL" } pre { code { (sql) } } }
    }
}

/// `maud!` has no name with a hyphen for an element, so this is written as text.
pub(super) fn chart(option: &serde_json::Value, height: &str) -> Raw<String> {
    let option = escaped(&option.to_string());
    Raw::dangerously_create(format!(
        r#"<ds-echarts option="{option}" style="height: {height}; width: 100%; display: block;"></ds-echarts>"#
    ))
}

/// From the lowest to the highest, each with two digits that count, and in millions where the
/// highest is that high and the lowest at least a tenth of one.
pub(super) fn range(values: impl Iterator<Item = f64> + Clone) -> Option<String> {
    let (least, most) = (values.clone().reduce(f64::min)?, values.reduce(f64::max)?);
    let about = |cells: f64| {
        let power = 10_f64.powf(cells.log10().floor() - 1.0).max(1.0);
        (cells / power).round() * power
    };
    let (least, most) = (about(least), about(most));
    if least < 1e5 || most < 1e6 {
        return Some(format!("{} to {}", grouped(least), grouped(most)));
    }
    let millions = |cells: f64| match cells / 1e6 {
        part if part < 1.0 => format!("{part:.2}"),
        few if few < 10.0 => format!("{few:.1}"),
        many => grouped(many),
    };
    Some(format!("{} to {} million", millions(least), millions(most)))
}

/// The names beside the strokes of their lines, so that nobody has to look up a color.
pub(super) fn names(first: &str, second: &str) -> impl Renderable {
    let named = |name: &str, kind| {
        let (color, line) = stroke(kind);
        let name = name.to_owned();
        maud! {
            span class="stroke" style=(format!("border-block-start: 2px {line} {color}")) {}
            (name)
        }
    };
    let is_alone = first == second;
    maud! {
        @if is_alone {
            span { (named(first, None)) }
            span { span class="stroke" {} "alone" }
        } @else {
            span { (named(first, Some(0))) }
            span { (named(second, Some(1))) }
        }
    }
}
