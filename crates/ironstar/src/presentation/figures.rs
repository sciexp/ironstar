//! What the pages of figures share, `/dashboard` and those below it: how they find their dataset,
//! what stands around the figures, and how numbers and names are written there.

use axum::http::StatusCode;
use axum::response::Response;
use hypertext::Raw;
use hypertext::prelude::*;
use ironstar_analytics_infra::{Readable, Tables};
use ironstar_database::Database;
use ironstar_run::MayBeUsed;

use super::components::escaped;
use super::layout::page;
use super::plot::{grouped, stroke};
use crate::application::data::{DataLog, readable, usable_data};
use crate::infrastructure::assets::AssetManifest;

/// The pages, each with the words of a link to it.
const PAGES: [(&str, &str); 3] = [
    ("/dashboard", "predator and prey in ten chemostats"),
    ("/dashboard/pairs", "eight green algae, alone and in pairs"),
    (
        "/dashboard/disturbed",
        "bacteria and their predator under disturbance",
    ),
];

/// Leads from one of the pages to the others.
pub(super) fn others(here: &str) -> impl Renderable {
    let others: Vec<_> = PAGES.iter().filter(|(path, _)| *path != here).collect();
    maud! {
        p {
            "The other datasets that come with ironstar: "
            @for (place, (path, words)) in others.iter().enumerate() {
                @if place > 0 { " and " }
                a href=(path) { (words) }
            }
            "."
        }
    }
}

/// The newest version of a dataset, and what may be read, if there is one and a folder for tables.
pub(super) async fn newest(
    tables: Option<Tables>,
    database: Database,
    data: &str,
) -> Result<Option<(Readable, MayBeUsed)>, StatusCode> {
    let log = DataLog::new(database);
    let failed = |error| {
        tracing::error!(%error, "Could not read which data may be used");
        StatusCode::INTERNAL_SERVER_ERROR
    };
    let mut usable = usable_data(&log).await.map_err(failed)?.into_iter();
    let newest = usable.rfind(|(name, _)| name.data.0 == data);
    let (Some(tables), Some((_, what))) = (tables, newest) else {
        return Ok(None);
    };
    let may = readable(&tables, &log).await.map_err(failed)?;
    Ok(Some((may, what)))
}

/// A page of figures, with the script that draws them.
pub(super) fn whole(
    assets: &AssetManifest,
    title: &str,
    drawn: Result<Raw<String>, String>,
) -> Result<Response, StatusCode> {
    let content = drawn.map_err(|why| {
        tracing::error!(error = %why, title, "Could not draw the page");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    let components = format!("/static/{}", assets.resolve("bundle.js"));
    let content = maud! {
        main class="center stack broad" { (content) }
        script defer type="module" src=(components) {}
    };
    Ok(page(assets, title, content))
}

pub(super) fn nothing(title: &str) -> impl Renderable {
    maud! {
        main class="center stack" {
            h1 { (title) }
            p { "The dataset of this page is not there. " code { "ironstar --local" } " brings it in when it starts." }
        }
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
