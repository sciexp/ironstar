//! `GET /`: where one begins.

use std::sync::Arc;

use axum::extract::State;
use axum::response::Response;
use hypertext::prelude::*;
use ironstar_door::Door;

use crate::infrastructure::AssetManifest;
use crate::presentation::layout::page;

pub async fn start_page(
    State(door): State<Option<Arc<Door>>>,
    State(assets): State<AssetManifest>,
) -> Response {
    let content = maud! {
        main class="center stack" {
            h1 { "ironstar" }
            ul class="stack" {
                li { a href="/todos" { "To-do list" } }
                li { a href="/charts/pelts" { "Hares and lynxes" } }
                li { a href="/data" { "Data" } }
                li { a href="/runs" { "Runs" } }
                @if door.is_some() {
                    li { a href="/you" { "You" } }
                }
            }
        }
    };
    page(&assets, content)
}
