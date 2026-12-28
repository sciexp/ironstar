//! `GET /`: where one begins.

use axum::extract::{Extension, State};
use axum::response::Response;
use hypertext::prelude::*;
use ironstar_door::Entrance;

use crate::infrastructure::AssetManifest;
use crate::presentation::layout::page;

pub async fn start_page(
    Extension(entrance): Extension<Entrance>,
    State(assets): State<AssetManifest>,
) -> Response {
    let content = maud! {
        main class="center stack" {
            h1 { "ironstar" }
            ul class="stack" {
                li { a href="/dashboard" { "Dashboard" } }
                li { a href="/todos" { "To-do list" } }
                li { a href="/data" { "Data" } }
                li { a href="/runs" { "Runs" } }
                @if let Entrance::SignIn(_) = &entrance {
                    li { a href="/you" { "You" } }
                }
            }
        }
    };
    page(&assets, "ironstar", content)
}
