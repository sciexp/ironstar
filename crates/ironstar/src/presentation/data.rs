//! `GET /data`: the data that may be used, each version with where it comes from and who answers
//! for it.
//!
//! Data belong to no person: whoever runs ironstar brings them in, and everybody who may use it
//! sees them.

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use hypertext::prelude::*;
use ironstar_database::Database;
use ironstar_run::{Column, DataRef, InUnit, Kind, Layout, License, MayBeUsed, SourceFile};

use super::chart::drawn;
use super::layout::page;
use crate::application::data::{DataLog, usable_data};
use crate::infrastructure::assets::AssetManifest;
use crate::state::AppState;
use ironstar_door::List;

pub fn list() -> List<AppState> {
    List::default().page("/", data_page)
}

async fn data_page(
    State(database): State<Database>,
    State(assets): State<AssetManifest>,
) -> Result<Response, StatusCode> {
    let mut all = usable_data(&DataLog::new(database))
        .await
        .map_err(|error| {
            tracing::error!(%error, "Could not read which data may be used");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;
    all.reverse();
    Ok(page(&assets, "Data", listed(&all)))
}

/// The newest first.
fn listed(all: &[(DataRef, MayBeUsed)]) -> impl Renderable {
    maud! {
        main class="center stack" {
            h1 { "Data" }
            @if all.is_empty() {
                p { "No data may be used yet. The description of ironstar says how to bring in a first table." }
            }
            @for (place, (name, what)) in all.iter().enumerate() {
                (version(name, what))
                // The chart shows the newest version, which comes first here.
                @if !all.iter().take(place).any(|(newer, _)| newer.data == name.data)
                    && drawn(&what.description.layout).is_ok() {
                    p { a href=(format!("/charts/{}", name.data.0)) { "Chart of " (&name.data.0) } }
                }
            }
        }
    }
}

fn version(name: &DataRef, what: &MayBeUsed) -> impl Renderable {
    let description = &what.description;
    maud! {
        section class="stack" {
            h2 { (&name.data.0) ", version " (name.version) }
            (origin(what))
            (columns(&description.layout))
        }
    }
}

/// What each column holds, in which unit, and what it means.
pub(super) fn columns(layout: &Layout) -> impl Renderable {
    maud! {
        table {
            thead { tr { th { "Column" } th { "What" } th { "Unit" } th { "Meaning" } } }
            tbody {
                @for column in &layout.columns {
                    tr {
                        td { (&column.name) }
                        td { (kind(&column.kind)) }
                        td { (unit(column)) }
                        td { (&column.meaning) }
                    }
                }
            }
        }
    }
}

/// Where the data come from and whom to ask, beside whatever shows them.
pub(super) fn origin(what: &MayBeUsed) -> impl Renderable {
    let description = &what.description;
    maud! {
        @for file in description.files.iter().take(1) { (source(file)) }
        @if description.files.len() > 1 {
            details {
                summary { "The other files: " (description.files.len() - 1) }
                @for file in description.files.iter().skip(1) { (source(file)) }
            }
        }
        p { "Whom to ask: " (&description.owner) "." }
        p { "SHA-256 of the program that read it: " code { (&what.read_by) } }
    }
}

fn source(file: &SourceFile) -> impl Renderable {
    let license = match &file.license {
        Some(License::Stated(terms)) => terms.as_str(),
        Some(License::NoneStated) => "none stated",
        None => "not looked at",
    };
    let day = file.downloaded.map_or_else(String::new, |d| {
        format!(" Fetched on {:04}-{:02}-{:02}.", d.year, d.month, d.day)
    });
    maud! {
        p { "Origin: " (&file.origin) "." (day) " License: " (license) "." }
        p { "SHA-256 of the file: " code { (&file.checksum) } }
    }
}

fn kind(kind: &Kind) -> String {
    match kind {
        Kind::WholeNumber => "whole number".to_owned(),
        Kind::Decimal => "number".to_owned(),
        Kind::Text => "text".to_owned(),
        Kind::Count => "count".to_owned(),
        Kind::Estimate => "estimate".to_owned(),
        Kind::Code(release) => format!("code from {} {}", release.ontology, release.name),
    }
}

fn unit(column: &Column) -> &str {
    match &column.unit {
        Some(InUnit::Unit(unit)) => unit,
        Some(InUnit::None) => "none",
        None => "not known",
    }
}

#[cfg(test)]
#[expect(clippy::expect_used, reason = "tests")]
mod tests {
    use super::*;
    use crate::application::data::days::days;
    use ironstar_run::{DataSetId, TableRef};

    #[test]
    fn a_chart_is_offered_only_where_there_are_numbers_to_draw() {
        let set = days("somebody").expect("a set");
        let of = |description| {
            let data = DataSetId("days".to_owned());
            let name = DataRef {
                data: data.clone(),
                version: 1,
            };
            let what = MayBeUsed {
                data,
                description,
                table: TableRef {
                    name: name.table_name(),
                    version: 1,
                },
                read_by: "9eb1eb22".to_owned(),
            };
            listed(&[(name, what)]).render().into_inner()
        };
        let mut description = set.description().clone();
        let page = of(description.clone());
        assert!(page.contains("/charts/days"));
        assert!(
            page.contains("that read it: <code>9eb1eb22</code>"),
            "{page}"
        );
        for column in &mut description.layout.columns {
            column.kind = Kind::Text;
        }
        let words = of(description);
        assert!(words.contains("days, version 1"), "{words}");
        assert!(!words.contains("/charts/"), "{words}");
    }
}
