//! `GET /data`: the data that may be used, each version with where it comes from and who answers
//! for it.
//!
//! Data belong to no person: they come in by a command, and everybody who may use ironstar sees
//! them.

use axum::extract::State;
use axum::response::Response;
use axum::routing::get;
use axum::{Router, http::StatusCode};
use hypertext::prelude::*;
use ironstar_database::Database;
use ironstar_run::{Column, DataRef, InUnit, Kind, Licence, MayBeUsed, SourceFile};

use super::layout::page;
use crate::application::data::{DataLog, usable_data};
use crate::infrastructure::assets::AssetManifest;
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new().route("/", get(data_page))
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
    let content = maud! {
        main class="center stack" {
            h1 { "Data" }
            @if all.is_empty() {
                p { "No data may be used yet. " code { "ironstar pelts <file> <whom>" } " brings the first." }
            }
            @for (name, what) in &all {
                (version(name, what))
            }
        }
    };
    Ok(page(&assets, content))
}

fn version(name: &DataRef, what: &MayBeUsed) -> impl Renderable {
    let description = &what.description;
    maud! {
        section class="stack" {
            h2 { (&name.data.0) ", version " (name.version) }
            @for file in &description.files {
                (source(file))
            }
            p { "Whom to ask: " (&description.owner) ". Version of its table: " (what.table) "." }
            table {
                thead { tr { th { "Column" } th { "What" } th { "Unit" } th { "Meaning" } } }
                tbody {
                    @for column in &description.layout.columns {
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
}

fn source(file: &SourceFile) -> impl Renderable {
    let licence = match &file.licence {
        Some(Licence::Stated(terms)) => terms.as_str(),
        Some(Licence::NoneStated) => "none stated",
        None => "not looked at",
    };
    let day = file.downloaded.map_or_else(String::new, |d| {
        format!(", fetched on {:04}-{:02}-{:02}", d.year, d.month, d.day)
    });
    maud! {
        p { "From " (&file.origin) (day) ". Licence: " (licence) "." }
        p { "SHA-256 " code { (&file.checksum) } }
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
