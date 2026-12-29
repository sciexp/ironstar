---
version: alpha
name: ironstar
description: The pages of ironstar, a self-hosted web application for keeping scientific tables together with their provenance; rendered on the server and kept plain so that the data stand out.
omitted:
  - section: colors
    reason: "Every color is a custom property in crates/ironstar/web/styles/look/palette.css."
  - section: typography
    reason: "The typefaces are in crates/ironstar/web/styles/look/faces.css and the four text sizes in crates/ironstar/web/styles/scale.css."
  - section: spacing
    reason: "The four spaces and the measure are in crates/ironstar/web/styles/scale.css."
  - section: rounded
    reason: "The one radius is --radius in crates/ironstar/web/styles/scale.css."
  - section: motion
    reason: "The one duration is --time-answer in crates/ironstar/web/styles/scale.css."
  - section: components
    reason: "The blocks are in crates/ironstar/web/styles/blocks.css, and crates/ironstar/web/parts.html shows each of them."
---

# The pages of ironstar

## Overview

ironstar is a self-hosted web application, written in Rust, for keeping scientific tables together with their provenance and for running analysis programs on them.
[`README.md`](README.md) says what it does and how to try it, and [`crates/README.md`](crates/README.md) how its crates divide the work and how the event log, the Decider and a command work.
This file is about the pages: how they are built, which rules they follow and why, and which file and which check belong to a change.
It is written for whoever changes them, in ironstar or in a program started from it.
It follows the [design.md format](https://github.com/google-labs-code/design.md), which fixes Overview and the sections from Colors to Components and their order; the other sections are additions.

The pages show data that belong to whoever runs ironstar, so a page is plain and the data stand out.
Where two rules conflict, the earlier of these four comes first:

1. The page is true about the data: a number has its unit, a missing value stays missing, and the origin of the data stands beside them ([Tables](#tables), [Charts](#charts)).
2. The page is true about what is happening: it shows a change once the server has stored it, and it says when a request failed ([Pessimistic updates](#pessimistic-updates), [Refusals and failures](#refusals-and-failures)).
3. Everybody can use the page: without telling red from green ([Colors](#colors)), on a narrow screen ([Layout](#layout)), with motion reduced ([Motion](#motion--micro-interaction)), by keyboard and with a screen reader ([Controls](#controls)).
4. Only then, how the page looks.

The pages break these rules in known places.
[Known weaknesses](#known-weaknesses) lists them and says whether to copy each; the sections before it state the rules only.

Colors, sizes and typefaces have their values in the CSS files and nowhere else, with two exceptions.
The colors of the mark, ironstar's logo, and of the letters in its two name files are also written into the SVG files.
The sizes of the chart and of the loading indicator stand in the Rust and the TypeScript that write them.
This file gives names and roles, and its front matter names the file for each kind of value.

Statements about [Datastar](https://data-star.dev), the one script library of the pages, were read from the vendored release 1.0.5.
Statements about what [Apache ECharts](https://echarts.apache.org) does by default were read from its documentation and say so where no test here covers them.

These are the pages.
A file without a folder is in `crates/ironstar/src/presentation/`.

| Path | Shows | Written in | Kept current by |
|---|---|---|---|
| `/` | links to `/todos`, `/data` and `/runs`, and with sign-in to `/you` | `start.rs` | nothing; it does not change |
| `/todos` | a to-do list, the example of a list that changes while it is open | `todo_templates.rs`, handlers in `todo.rs` | a feed |
| `/data` | every admitted version of every dataset: origin, license, contact, columns | `data.rs` | a reload |
| `/dashboard` | figures and tables of the first dataset that comes with ironstar, each from an SQL query that the page shows | `dashboard.rs`, `plot.rs` | a feed, while its dataset is being brought in or could not be; the figures stand in the page |
| `/dashboard/pairs` | the second dataset: a small figure for each pair of eight algae, all from one SQL query | `pairs.rs`, `plot.rs` | a feed, while its dataset is being brought in or could not be; the figures stand in the page |
| `/dashboard/disturbed` | the third dataset: bacteria and their predator, a figure for each of three treatments, and the correction with which the file was accepted | `disturbed.rs`, `plot.rs` | a feed, while its dataset is being brought in or could not be; the figures stand in the page |
| `/charts/{data}` | a bar chart of the newest admitted version of one dataset | `chart.rs`, `chart_templates.rs` | one request for the values when the page loads |
| `/runs` | a form that starts a run, and every run with its state | `runs.rs` | a feed |
| `/runs/{run}` | the table that a run computed | `runs.rs` | a reload |
| `/sign-in`, `/you`, `/people` | sign-in, linked accounts, who has which right; present only where sign-in is configured | `crates/ironstar-door/src/pages.rs` | ordinary HTML forms |

## Where to change what

In this table, a path that begins with `web/`, `src/` or `tests/` is below `crates/ironstar/`.
A flake check is one of the named checks that `just nix check` and the continuous integration run.

| To change | Open | Checked by |
|---|---|---|
| a color | `web/styles/look/palette.css` ([Colors](#colors)) | nothing, except the chart's title: `the words of a chart can be read on a light page`, and its twin for dark, in `e2e/controls.spec.ts` |
| a typeface | `web/styles/look/faces.css`, `web/styles/look/fonts/`, `THIRD-PARTY.md` ([Typography](#typography)) | nothing |
| a size, space, radius or duration | `web/styles/scale.css` | nothing |
| the look of an HTML element | `web/styles/page.css` ([The cascade layers](#the-cascade-layers)) | nothing |
| a block | `web/styles/blocks.css`, and its example in `web/parts.html` | nothing |
| a composition | `web/styles/compositions/`, and the import in `web/styles/main.css` | nothing |
| the mark or the name | `web/mark/` and the places in the code that hold the name ([The mark and the name](#the-mark-and-the-name)) | for the name: `a_page_says_in_its_title_what_it_is` in `src/presentation/layout.rs`, and the tests in `e2e/controls.spec.ts` that look for the link "ironstar" |
| the head, the navigation bar, the notice | `src/presentation/layout.rs` | the unit tests there and `tests/all/layout_integration.rs`; the notice by `what the server refuses is said on the page`, `an error in the server is said, whichever control it was`, `whoever is signed out meanwhile is told so` and `a lost connection is said, and that it is back` in `e2e/controls.spec.ts`, and for a feed that is away by the tests of the next row |
| a page or its words | its file in the table of pages | the compiler, for the variants of a domain type ([From a domain type to a part of a page](#from-a-domain-type-to-a-part-of-a-page)); the unit tests in the file |
| a control of `/todos` | `src/presentation/todo_templates.rs` | `the to-do page has no control that is not pressed here` in `e2e/controls.spec.ts`, which compares the labels of the controls with a list, and the tests after it, which press each one; `Add pressed twice adds one entry`; `Add sent again after a lost answer adds one entry` |
| a command route | the `list()` of its module, and `tests/all/commands.txt` | `every_command_stands_here_with_its_right` in `tests/all/commands.rs`, which compares the routes with that file |
| a feed | the handler of the page; `keep` in `src/presentation/layout.rs`; `crates/ironstar-live/src/` | `after_a_lost_connection_the_list_is_whole` and `an_event_between_listening_and_reading_counts_once` in `tests/all/feeds.rs`; `tests/all/todo_feed.rs`; the unit test in `crates/ironstar-live/src/follow.rs`, which also expects the line `retry: 1000`; in `e2e/sse-lifecycle.spec.ts`, `the list is whole after a lost connection` and, behind a proxy inside the test, `comes back more often than Datastar does by itself`, `comes back after an end without an error`, `/todos waits longer and longer while a proxy answers 502`, `/runs waits longer and longer while a proxy answers 503`, `says that the session has ended, and asks no more` and `does not send a command again` |
| a sign-in page | `crates/ironstar-door/src/pages.rs` | `tests/all/sign_in.rs`, over HTTP |
| a table of data | `table` and `words` in `src/presentation/runs.rs`, `origin` in `src/presentation/data.rs` | two numeric cells of a computed table, in `a_killed_server_takes_its_runs_up_again` in `tests/all/runs.rs`, and the checksum of the reading program, in `a_chart_is_offered_only_where_there_are_numbers_to_draw` in `src/presentation/data.rs`; nothing else |
| the chart option | `src/presentation/bar_chart_transformer.rs`, and `name_axes` in `src/presentation/chart.rs` | `bar_chart_null_values_handled`, `an_axis_says_its_unit_only_where_all_its_columns_have_it` and `the_chart_shows_the_table_or_says_what_is_missing` in those files |
| the chart element | `web/components/ds-echarts.ts` | the flake check `ironstar-web`: the TypeScript compiler, and Vitest with ECharts replaced by a mock; the drawing by `a bar of the chart, the only control of its page beside the way back` in `e2e/controls.spec.ts` |
| the release of Datastar | `just bun datastar <release>` | the flake check `datastar-pin`, which fails on an option of a Datastar request that the pinned release does not know |
| remove the example page `/todos` | the places listed below this table | the compiler; the Rust tests and the browser tests named there |

In the development shell, `just rust test` runs the Rust tests, `just e2e test` the browser tests, and `just nix check` every flake check, among them `ironstar-web`, `ironstar-e2e` and `datastar-pin`.
[`e2e/README.md`](e2e/README.md) says how the browser tests run and what they leave out, and [`crates/ironstar/README.md`](crates/ironstar/README.md#a-new-page-over-data-that-exists) has the edit loop.
[What nothing checks](#what-nothing-checks) is the list of what all of these leave open.

To remove the example page `/todos`, so that the program compiles again:

1. Delete `src/presentation/todo.rs` and `src/presentation/todo_templates.rs`.
2. In `src/presentation/mod.rs`, delete the lines `pub mod todo;` and `pub mod todo_templates;`, the two `pub use` lines that name them, and the line `.below("/todos", todo::list())` in `list()`.
3. In `src/state.rs`, delete the `use` of `TodoAppState`, the `impl FromRef<AppState> for TodoAppState` and the unit test `from_ref_todo_app_state`; then the field `todo_repo`, the two lines in `AppState::new` that fill it, and the `use ironstar_todo::…` line, which nothing uses any more.
4. In `src/presentation/start.rs`, delete the link.
5. In `tests/all/commands.txt`, delete the five lines that begin with `todo`.

The program compiles after these, and the Rust tests do not until they are changed too.
`tests/all/todo_feed.rs`, with its `mod` line in `tests/all/main.rs`, tests only this page; `tests/all/at_once.rs` and `tests/all/feeds.rs` mount `todo::list()`; `tests/all/sign_in.rs`, `tests/all/one_program.rs` and `tests/all/telemetry.rs` ask the running program for `/todos`.
All four files in `e2e/` open `/todos`.
The crate `ironstar-todo`, `src/application/todo/`, the line for it in `commands!` and its variant of `CommandPipelineError` compile without the page and can stay; `tests/all/kept_file.rs` uses them.

## How a page is served and kept current

ironstar is a hypermedia application: the server holds the domain state and sends HTML, and the browser shows it.
This fits where the server is the authority for the state and an interaction may wait for a round trip.
An application that must work offline, or answer faster than a round trip, needs another design.

[`crates/README.md`](crates/README.md#the-path-of-one-command) follows one command from the form through the Decider and the event log to every open window, with a diagram, and explains event sourcing, the Decider and who owns a stream of the log.
This section adds what the browser and the templates do.
In short: the first response is the complete page.
The page then opens one long-lived request, its feed, on which the server sends HTML whenever the log has changed.
A button sends a short request whose answer carries nothing the page uses, and the result arrives on the feed.

### Rendering on the server

Every page is complete HTML when it leaves the server.
The templates are Rust functions that return `impl Renderable`, written, but for the helpers in `components.rs` and the chart element, with the `maud!` macro of the [`hypertext`](https://github.com/vidhanio/hypertext) crate, which escapes every interpolated value.
The first response already holds the current state: the to-do list, the runs, the table.
Apart from the values of the chart, nothing is fetched as JSON to build a page, and there is no client-side router, no client-side template and no hydration.

The reason is the path of a domain value to the screen.
With rendering on the server, each value becomes words in one Rust function, and the compiler checks that function against the domain type ([From a domain type to a part of a page](#from-a-domain-type-to-a-part-of-a-page)).

`base_layout` in `layout.rs` writes the document: the head, the navigation bar, the notice, then the page's `main`.
The notice is the banner that appears at the top of the window when a request fails ([Refusals and failures](#refusals-and-failures)).
A new page handler returns `page(&assets, title, content)` from the same file; `/todos` and the chart page still call `base_layout` themselves.

Because the lists and tables are in the first response, they can be read without JavaScript.
Commands on `/todos` and `/runs`, the feeds and the chart need Datastar; the forms there have no `action`.
The sign-in pages are ordinary forms that post.

### Datastar

Datastar is a script that reads `data-*` attributes in the HTML.
It is on every page, vendored as `crates/ironstar/web/vendor/datastar.js` at the release that `datastar.json`, beside this file, pins.
The pages use it for three things:

- to send a command, as in `data-on:click="@post('/runs/api/…/cancel')"`;
- to open the page's feed, as in `"data-init"=(keep("/todos/api/feed"))`, which writes an `@get` that runs when the element enters the page, and to morph what arrives on it into the page;
- to hold a few signals, which are named reactive values in the browser.

`@get` and `@post` send a request with `fetch` and read the answer as server-sent events (SSE).
Apart from the chart's custom element, no page has script of its own beyond the expressions in these attributes.

### The feed: one request to read, short requests to write

A page reads through one long-lived SSE response, its feed, and writes through short requests.
SSE is enough because the feed runs one way, from the server to the browser, over ordinary HTTP.

A command is a `POST` or `DELETE` to a route registered with `.command(…)`.
Its handler answers `202 Accepted` once the events are stored, and the page ignores the body.
Loading the stream, deciding and appending are one write transaction; publication on the event bus follows the commit, and a publication that fails undoes nothing.

A feed is a `GET` route whose handler calls `live` in `live.rs`, which subscribes to the event bus and calls `feed` in the crate `ironstar-live`; [`crates/ironstar-live/README.md`](crates/ironstar-live/README.md) has its contract.
The handler passes a function, called `look` there: given the log position up to which the page has been sent, it reads the log and returns the new position with the HTML to send, or nothing when the position is the same.
`look` runs when the page connects, after every notification from the event bus, and after 15 seconds without one.
The notification says only that something of this aggregate type changed.
So a notification that is lost, repeated or late can make a page late, by at most those 15 seconds, and never wrong.

The position is kept by the feed for the time of one connection and starts at `NOTHING_SENT`.
The first look therefore sends the whole list although the first response already held it.
So what happened between rendering the page and opening the feed is not missed, and it makes a page right again after a lost connection.

Finding the server again is the work of `keep` in `layout.rs`, which writes the `@get` for the `data-init` of a feed.
With it, Datastar asks for the feed again after every end but a refusal, whether the connection broke, ended in an orderly way or was answered with a status of 500 or above.
It asks after 1 second, then after twice as long each time, up to 30 seconds, and as often as it takes.
The feed sends the line `retry: 1000` after its first look, which sets that wait back to 1 second once a connection has worked.
For as long as the feed is away, the notice says that the server does not answer.
A refusal, which is a status from 400 to 499, ends the feed: the notice says which it was and aborts the request, and the page has to be loaded again.
Left to its defaults, Datastar would ask at most 10 times over the life of a request, and not at all after an orderly end or after an error status.
A command is sent with those defaults: one that got no answer is repeated, and one that was answered with an error is not.

ironstar ends its feeds with an error when it stops (`end_with` in `crates/ironstar/src/main.rs`).
Datastar closes a feed while the tab is hidden and opens it again when the tab is shown.
By default it also aborts a running request when another with the same method and URL starts.
`keep` gives each feed an `AbortController` of its own in the place of that rule, the one with which the notice ends a refused feed.
The forms pass `requestCancellation: 'disabled'`, so that the second of two quick submissions does not abort the first.

Limits:

- No read model is stored. At each look, the feed of `/todos` reads all to-do events in the principal's streams, compares the position, and folds them with `todo_view`, a `View` of `ironstar-core`, only when it has changed; the feed of `/runs` folds first and compares then. The cost grows with the log and was not measured on a large one.
- Without the event bus (`IRONSTAR_ENABLE_ZENOH=false`) a feed answers 503. The page stays as it was first rendered, goes on asking, and says all the time that the server does not answer.
- At each look, also one that sends nothing, `Guest::still` asks whether the principal may still be here, and the feed ends when not.
- The chart page has no feed. It asks for its values once.

### Morphing whole elements

A feed does not send differences.
At a change, `/todos` gets the complete `ul#todo-list` and `footer#todo-footer`, and `/runs` the complete `ul#runs`.
Each is sent as a `datastar-patch-elements` event, which `patch` in `ironstar-live` builds, and Datastar morphs the element that has the same `id`: it changes the nodes that differ and leaves the others.
The server then needs no knowledge of what the browser currently shows.

`patch_at` also sets the `id` of the SSE event to the log position, and Datastar sends the last such `id` back as `Last-Event-ID` when it retries.
The feeds do not read it, because a page that comes back needs the whole list or line.

Four rules follow for an element that a feed patches.

- It has a stable `id` and is present in the first response. The to-do footer is rendered hidden while the list is empty, so that a later patch finds it.
- One function renders it for the first response and for the patch (`todo_list`, `todo_footer`, `shown`), so the two cannot differ.
- A field that a person types into stands outside it, so a patch cannot touch what is being typed. Buttons and checkboxes may stand inside, as in the rows of both lists.
- An element that manages its own DOM carries `data-ignore-morph`. The chart is the only one.

Limit: the whole list travels at every change, so the cost of a change grows with its length.

### Signals

No signal holds domain state.
The signals are these, apart from those of the chart ([Charts](#charts)).

| Signal | Set by | Holds |
|---|---|---|
| `$input` on `/todos`; `$data`, `$seconds` on `/runs` | `data-bind` on a form field | what is typed or chosen |
| `$_sent` | the to-do form | the text of the request that is under way |
| `$isFetching`, `$starting`, `$handing`, `$clearing`, `$fetching_<id>`, `$stopping_<id>` | `data-indicator` on the element that sends | `true` while that element's request runs; it shows the loading indicator |
| `$_refused`, `$_lost`, `$_cut` | the notice, `notice()` in `layout.rs` | the sentence for the last failed request, whether Datastar is repeating a request other than the feed, and whether the feed is away |

Datastar does not send a signal whose name begins with an underscore.
A command carries its arguments in the URL or in an explicit `payload`, and no handler reads the signals.

### Pessimistic updates

The page shows a change only after the server has stored it.
A press sends the command, a loading indicator turns beside the control while the request runs, and the list changes when the feed delivers it.
An optimistic update would show an entry that the Decider may still refuse, which the second of the four rules excludes.

What was typed stays until the server has taken it: `add_todo_form` in `todo_templates.rs` empties the field only when no request of the form is under way any more, the last one has finished without a refusal, and the field still holds what was sent last.
While a request is under way, the same text is not sent a second time.
The form sends its command under an idempotency key, which is an id that the server rendered into the form, a slash and a count (`Keyed` in `src/presentation/once.rs`).
A request that Datastar repeats carries the same key, so the server stores the entry once and answers the repetition as it answered the first.
The key stands for what is sent: the same text after an answer that never came goes out under the same key, and every other press counts up first, so another text is a new command, stored at its first press.

A page can be behind, while its feed is down or between two looks, and then offers a control that no longer fits.
A command carries no version of the state it was composed against, so the Decider decides it against the state as it is, and refuses it or does nothing.

## Adding a page

The rules, the events and the view of a new aggregate come first and are not part of the pages.
[`crates/README.md`](crates/README.md#a-new-aggregate-with-a-page) has those steps, from the specification to the line in `commands!`.
[`crates/ironstar/README.md`](crates/ironstar/README.md#a-new-page-over-data-that-exists) has the smallest page, one that only reads, and says how to load a first table of your own.

What follows is the page side of a page that changes while it is open: a list of laboratory samples, each with a button "Archive".
It is `/todos` and `/runs` with the names changed.
How a sample gets into the list is left out; `create_todo` and `add_todo_form` show it.

The aggregate `Sample`, with its commands, events, view and query, is assumed to exist as its to-do counterpart does.
`SampleAppState` stands in this file, with its `ForGuest`, as `TodoAppState` does in `todo.rs`, and needs `ForGuest` and `ZenohEventBus` imported besides.
The type of a refusal needs a variant and a `From` in `CommandPipelineError` (`application/error.rs`) and an arm in `presentation/error.rs`, which gives it its HTTP status.

The fragment, with its `id`, in one function that the page and the feed both call:

```rust
// crates/ironstar/src/presentation/samples.rs
use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::sse::Event;
use axum::response::{IntoResponse, Response};
use chrono::Utc;
use hypertext::prelude::*;
use uuid::Uuid;

use ironstar_door::Verb::Post;
use ironstar_door::{Guest, List, Mine};
use ironstar_event_store::{EventRepository, EventStoreError};
use ironstar_live::{NOTHING_SENT, patch_at};

use crate::application::give;
use crate::infrastructure::assets::AssetManifest;
use crate::presentation::components::loading_spinner;
use crate::presentation::error::AppError;
use crate::presentation::layout::{keep, page};
use crate::presentation::live::live;
use crate::presentation::rights::{CHANGE, READ};
use crate::state::AppState;
// and SampleCommand, SampleEvent, SampleId, SampleItemView, sample_view, query_all_samples

fn sample_list(samples: &[SampleItemView]) -> impl Renderable {
    maud! {
        ul id="samples" class="stack" {
            @if samples.is_empty() {
                li { "No sample yet." }
            }
            @for sample in samples {
                li class="cluster" {
                    span { (sample.name) }
                    @if sample.archived {
                        p class="text-2" { "archived" }
                    } @else {
                        button class="button small" type="button"
                            "data-indicator"=(format!("archiving_{}", sample.id))
                            "data-on:click"=(format!("@post('/samples/api/{}/archive')", sample.id)) { "Archive" }
                        (loading_spinner(&format!("archiving_{}", sample.id)))
                    }
                }
            }
        }
    }
}
```

The routes and the page, which renders the list and opens the feed from an element around it:

```rust
pub fn list() -> List<AppState> {
    List::default()
        .page("/", samples_page)
        .read("/api/feed", READ, samples_feed)
        .command(
            "sample archive",
            Post,
            "/api/{id}/archive",
            CHANGE,
            archive_sample,
        )
}

async fn samples_page(
    Mine(state): Mine<SampleAppState>,
    State(assets): State<AssetManifest>,
) -> Result<Response, AppError> {
    let shown = query_all_samples(&state.repo).await?;
    let content = maud! {
        main class="center stack" {
            h1 { "Samples" }
            div class="stack" "data-init"=(keep("/samples/api/feed")) {
                (sample_list(&shown.samples))
            }
        }
    };
    Ok(page(&assets, "Samples", content))
}
```

The feed, whose `look` function is `list_since`:

```rust
async fn samples_feed(
    guest: Guest,
    Mine(state): Mine<SampleAppState>,
) -> Result<impl IntoResponse, StatusCode> {
    let repo = state.repo;
    let bus = state.event_bus.as_deref();
    live(guest, bus, &["Sample"], NOTHING_SENT, move |known| {
        list_since(Arc::clone(&repo), known)
    })
    .await
}

async fn list_since(
    repo: Arc<EventRepository<SampleCommand, SampleEvent>>,
    known: i64,
) -> Result<(i64, Vec<Event>), EventStoreError> {
    let events = repo.fetch_since(&["Sample"], 0).await?;
    let latest = events.last().map_or(0, |e| e.sequence);
    if latest == known {
        return Ok((known, Vec::new()));
    }
    let view = sample_view();
    let shown = events.iter().fold((view.initial_state)(), |shown, stored| {
        (view.evolve)(&shown, &stored.event)
    });
    Ok((latest, vec![patch_at(sample_list(&shown.samples), latest)]))
}
```

The command, which answers when the event is stored and leaves the page to the feed:

```rust
async fn archive_sample(
    Mine(state): Mine<SampleAppState>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let command = SampleCommand::Archive {
        id: SampleId::from_uuid(id),
        archived_at: Utc::now(),
    };
    give(&state.repo, state.event_bus.as_deref(), command).await?;
    Ok(StatusCode::ACCEPTED)
}
```

Then declare `pub mod samples;` in `mod.rs`, mount the module with `.below("/samples", samples::list())` in its `list()`, and link the page from `start.rs`, because the navigation bar holds only the link to `/`.
Add the line `sample archive: change, Post /samples/api/{id}/archive` to `crates/ironstar/tests/all/commands.txt`, at the place that the order in `list()` gives it; the test compares the order too.

What the example shows:

- `Mine<T>` hands the handler a repository scoped to the principal, so each person gets a list of their own samples.
- The string `"Sample"` stands twice in the feed and once in the query, and must be the aggregate type of the command and of the event. Nothing checks that. Wrong in `live`, a change arrives up to 15 seconds late; wrong in `fetch_since`, the feed replaces the list by an empty one; wrong in the query, the first response is empty. The first two were tried.
- A state is a word ("archived"), and the button is absent where it could only be refused ([Controls](#controls)).
- The address in `data-on:click` is built in Rust. The id goes into a JavaScript string, which is safe for a UUID and not for free text.
- Each row has a signal of its own for its loading indicator, named after the id.
- The word is a `p` and the loading indicator a `span`. Datastar's morph reuses an element of the same kind, so a word in a `span` would take the place of the indicator and stay hidden with it. That was seen in headless WebKit, when the feed was faster than the answer to the `POST`, and not in Chromium.
- `SampleItemView` has an `id` that prints as a UUID, a `name` and `archived: bool`, and the state of the view has `samples`. `Archive` on an archived sample does nothing, as completing a completed to-do entry does.
- `READ` and `CHANGE`, from `rights.rs`, name the right an API key would need. ironstar gives out no API keys; a signed-in person needs the right `Use` for every route in a `List` and nothing more.

### When the data are shared

A list that every person sees is not read through `Mine<T>`.
A repository without a principal, `EventRepository::new`, sees only the streams that belong to nobody: those the program itself began and those written while ironstar ran without sign-in.
Datasets are such streams.
`/data` takes `State<Database>` in the place of `Mine<T>` and reads them with `EventRepository::all`, which returns the streams of everybody and of nobody; a shared list of what signed-in persons have begun needs `all` or `everybodys` too.
Nothing marks a handler that does so; whoever writes it decides what a person gets to see.

A list that several people change is not built.
A stream has one owner, and a command on a stream of somebody else is decided as if the stream were empty and refused when it would write.
[`crates/README.md`](crates/README.md#stream-ownership) has the rule and its one exception.

### When the fragment is a table

A feed can patch any element that has an `id`.
The feeds of the two lists patch a `ul`, and no feed patches a `table`, so the following was not tried here.
Put the `id` on the `table`, write its head by the rules of [Tables](#tables), and expect the whole table to travel at every change.
For rows of a dataset or of a computed table, the log says only which tables exist; the rows are in a Lance table, which `computed_page` in `runs.rs` reads through `Runs::computed`.

### Names you will type or search for

The identifiers are everyday English words.
[`crates/README.md`](crates/README.md#names-on-this-page) has the list for the crates, with `feed`, `follow`, `known`, `give`, `Guest` and `Mine<T>`; these are the ones of the pages.

| Identifier | Established term |
|---|---|
| `look` | the read function of a feed. `Look` in `ironstar-door` is something else, the layout callback for the sign-in pages |
| `patch`, `patch_at` | a Datastar `datastar-patch-elements` event; `patch_at` also sets the SSE `id` |
| `keep` | the `@get` that opens a feed and asks for it again after every end but a refusal |
| `List`, `.page`, `.read`, `.command` | route table: a page for people, a `GET` that an API key with the named right could also read, a request that changes something |
| `notice()`, `.notice` | the banner for a failed request, an ARIA live region with `role="alert"` |
| `Shown`, `shown` | read-model row of one run, and the template that renders the list of them |
| `Drawn`, `drawn`, `Offer` | view model of one run state. `drawn` in `chart.rs` is another function: it says whether a table can be charted |
| `MayBeUsed`, `usable_data` | the event that admits a version of a dataset, and the query for all admitted versions; the pages say that such data "may be used" |
| worker | the analysis program, in the setting `IRONSTAR_WORKER` and in the words of `/runs` |

## Colors

A state is said by a word and never by a color alone.
About 8% of men of European descent confuse red and green, and a word also reaches a screen reader.
So a run reads "runs", "stopped" or "failed: the data cannot be read", and the red of `.failed` is added to a word that is already there.

A hue is a role, and there are three.

- Blue marks what can be pressed or followed: links, buttons, the tick of a checkbox.
- Green marks where the reader is: the focus outline, and the rule beside a selected bar of the chart.
- Red marks a failure: a failed run, a dataset that could not be brought in, a chart that cannot be drawn, the notice. Amber is defined for a warning, and no rule uses it yet.

An ordinary state, such as waiting, running or done, gets no hue.

| Custom property | Role |
|---|---|
| `--color-surface` | the page; the text on a filled button |
| `--color-surface-alt` | a hovered button, the notice, the selection beside a chart |
| `--color-text` | text |
| `--color-text-muted` | text said about something (`.text-2`), a finished entry, the rule under a table head, the border of a field |
| `--color-separator` | hairlines between rows, under the navigation bar, around a `fieldset` |
| `--color-link` | blue as text and as line |
| `--color-here` | green as text and as line |
| `--color-link-mark`, `--color-here-mark` | the same hues, lighter, for fills and rules only |
| `--color-caution` | red |
| `--color-warning` | amber |

Every color except the two `-mark` colors has a light and a dark value, written as `light-dark(…)`.
The page follows the reader's system setting through `color-scheme: light dark`, and no page has a switch.

To give a program its own colors, change the values in `crates/ironstar/web/styles/look/palette.css`, or replace the import in `crates/ironstar/web/styles/tokens.css` by definitions of every name.
All other sheets use the names only.
Change the colors before the mark, because the mark repeats two of them ([The mark and the name](#the-mark-and-the-name)).
A new value must keep these properties.

- Each of `--color-text`, `--color-text-muted`, `--color-link`, `--color-here`, `--color-caution` and `--color-warning` has a contrast of at least 4.5 to 1 against `--color-surface` and against `--color-surface-alt`, in the light and in the dark value. That is the WCAG 2.2 minimum for text, and it covers the lines these colors draw, which need 3 to 1. The present palette meets it; this was computed from its values when this file was written.
- The `-mark` colors are too light for text on a light surface. They fill and rule.
- The three roles keep three hues that a reader can tell apart.

A company color goes into a role only where it has that role's hue: a blue into `--color-link`, a green into `--color-here`.
A red or orange one stays in the logo, because a red control would read as a failure, and a green one does not become the color of links, because green says where the reader is.
Whoever wants links in another hue changes the rule: all three roles then get new hues, and this section with them.

For a light scheme only, set `color-scheme: light` in `palette.css` and in the `meta` element of `base_layout`; `light-dark()` then takes the first value everywhere.
The chart does not follow that, see below.

Two things do not follow the palette.

- The chart takes its colors from ECharts: the default theme, or the theme `dark` when the system prefers dark, for which the element asks the browser itself. Its background is transparent, so `--color-surface` shows through. The colors of the bars are those of the theme. The place to change them is `updateOption` in `crates/ironstar/web/components/ds-echarts.ts`, where the element already reads the typeface from the page and merges it into the option: read the colors there and pass them as the option's `color` list. The `-mark` colors can be read as custom properties; any other comes back as the text `light-dark(…)`, so set it as the `color` of an element and read that element's computed `color`, as `e2e/controls.spec.ts` reads `--color-surface`. To pin the chart to the light scheme, give the element `theme="light"`; `dark` gives the dark one. Neither is built.
- The files of the mark contain the values of `--color-here-mark` and `--color-link-mark` as literals.

## Typography

There are two typefaces, named by what they are for.

| Custom property | For |
|---|---|
| `--font-body` | everything a reader scans or presses: text, headings, controls, labels; a sans-serif in regular and bold |
| `--font-code` | what is copied character by character: a checksum, an identifier, the name of a setting; a monospace in regular, the face of `code` |

The files are served by ironstar itself, as WOFF2, with `font-display: swap`.
Until a file has arrived, and where it is missing, the text stands in the reader's own sans-serif or monospace face.

There are four sizes: `--text-small`, `--text-body`, `--text-heading` for `h2` and `--text-title` for `h1`; `code` alone has a size relative to the text around it.
The body size is larger than a browser's default because this typeface has small lowercase letters, and a table set in it at the default size is hard to read.
With another typeface, set `--text-body` and `--text-small` again.
Only `h1` and `h2` are styled.

A column of numbers has the class `.number`, which aligns it at the end and asks for tabular figures.

To change a typeface:

1. Put the `.woff2` files into `crates/ironstar/web/styles/look/fonts/`. The build emits only files that the processed CSS names as `fonts/<name>.woff2`, with letters, digits, `_` and `-` in the name, and the program embeds no other font format.
2. Declare them with `@font-face` and set the two names in `crates/ironstar/web/styles/look/faces.css`.
3. Put the license text beside the files and record the typeface in `THIRD-PARTY.md`.

The face for `--font-code` must keep `0` and `O`, and `1` and `l`, apart, because people compare checksums in it.

## Layout

A page is one column in the middle of the window: `main class="center stack"`.
`.center` limits the column to `--measure`, the width at which text is read well.
No rule depends on the width of the window.
On a narrow screen the column narrows, a row of controls wraps, and a checksum breaks anywhere.

Distance shows what belongs together, and no box is drawn around a group, so there are no cards.
There are four spaces, `--space-tight`, `--space-near`, `--space-apart` and `--space-section`, and an element has no margin of its own, except the navigation bar and the notice: `page.css` sets the block margin of headings, paragraphs, lists, tables and fieldsets to zero, and the composition around them sets the distance.
A line separates rows of a table or a list, the head of a table from its body, and the navigation bar from the page.
A border encloses only what is typed into or pressed, and a `fieldset`.

### The cascade layers

`crates/ironstar/web/styles/main.css` imports every sheet into a cascade layer and declares their order.
A later layer overrides an earlier one whatever the specificity of the selectors.

| Layer, in order | Files | Holds | A rule belongs here when |
|---|---|---|---|
| `openprops` | the [Open Props](https://open-props.style) package | its custom properties; the sheets use its steps of size, font size, font weight, line height, border width and radius, and its spin animation | never; it is not edited |
| `theme` | `tokens.css` with `look/palette.css` and `look/faces.css`; `scale.css`; `page.css` | custom properties with a role as their name, and the look of HTML elements without a class | it defines a value, or it says how every instance of an element looks |
| `compositions` | `compositions/center.css`, `cluster.css`, `stack.css` | arrangement of children: direction, gap, wrapping, width | it places children and would be right whatever they are |
| `blocks` | `blocks.css` | parts that a template names by a class | it gives one named part its color, border or type |

To decide between the three kinds of rule, ask in this order.

1. Should every table, link or field on every page look like this? Then write a selector for the element in `page.css`. A template then needs no class, and a table written by somebody new looks right.
2. Does the rule only place children? Then it is a composition: `.stack` puts things below each other with `--space-apart`, and `--space-section` before an `h2` or a `section`; `.cluster` puts them in a row that wraps; `.center` makes the column. A new one gets its own file in `compositions/` and an import line in `main.css`.
3. Otherwise it is a block in `blocks.css`, and it gets an example in `crates/ironstar/web/parts.html`. A class that does one thing wherever it is put, as `.text-2` does, goes there too; there is no layer for utilities.

A literal value belongs in none of them: it gets a name in `scale.css` or in the palette, and the rule uses the name.
These literals remain: the size of `code`, the width and the offset of the focus outline in `page.css`, and the basis of `.field` in `blocks.css`.

Composition and block are those of [CUBE CSS](https://cube.fyi), and the three compositions are the Stack, Cluster and Center of [Every Layout](https://every-layout.dev); a variant is a second class, as in `.button.filled`, and not a `data-` attribute.

### The build

In `crates/ironstar/web`, `bun run build` runs PostCSS over `styles/main.css`, which inlines the imports, compiles nesting and `light-dark()`, and writes `styles/processed.css`.
Rolldown then writes the sheet, the fonts, the icons and the two scripts into `dist/` under names that contain a hash of their content, with a `manifest.json` that maps the plain names to them.
A template asks `AssetManifest::resolve` for each address.
A release build embeds `dist/` in the program.
A debug build, which `nix run` also starts, serves `dist/` from the working tree where that folder exists and the embedded files otherwise.

## Elevation & Depth

The pages are flat.
There is no shadow, no gradient and no glow; ironstar's own sheets and the templates contain none.
There are two surfaces, `--color-surface` and `--color-surface-alt`.
The only element above the others is the notice, which sticks to the top of the window so that it is seen wherever the reader has scrolled.

## Shapes

One radius, `--radius`, rounds buttons, fields and fieldsets.
The notice and the selection beside a chart are square, with a thick rule at their start.

No page has an icon: a word says it.
The loading indicator is the one drawn shape, an SVG arc with the label "Loading".

### The mark and the name

The mark is a two-color figure on a 16 by 16 grid, in `crates/ironstar/web/mark/`.

| File | Used by |
|---|---|
| `icon.svg`, `favicon.ico`, `apple-touch-icon.png` | every page: `rolldown.config.ts` emits them (`ICONS`), and `base_layout` links them |
| `name.light.svg`, `name.dark.svg` | the mark with the name beside it, for a light and a dark background; the head of `README.md` shows them, and no page does |

To replace the mark, replace the three files of the first row under the same names.
The two fills of the figure are the values of `--color-here-mark` and `--color-link-mark`, so a new palette needs new files; the two name files have a third fill, for the letters.

The name is text in these places: in `layout.rs` the link in the navigation bar, the suffix of the `<title>` and the comparison that leaves the suffix out; in `start.rs` the heading and the title; a sentence each in `data.rs` and `runs.rs`; the `aria-label` in `icon.svg`, `name.light.svg` and `name.dark.svg`; and `Name::new("ironstar")` in `crates/ironstar/src/main.rs`, which the sign-in pages show and which is also the prefix of the cookie names.
In the two name files the letters themselves are paths and must be drawn anew.
`Name::new` takes lowercase letters, digits and hyphens only and panics on anything else.

A logo in the navigation bar is not built; the bar shows the name as text.
To show one, add the file to `ICONS`, and in `base_layout` put an `img` into the link to `/`, with the address from `AssetManifest::resolve` and the name as its `alt`; for two schemes, a `picture` with a `source` for `(prefers-color-scheme: dark)`, as the head of `README.md` has it.
If the image takes the place of the word, two tests in `e2e/controls.spec.ts` that read the text of that link fail until they are changed: `the to-do page has no control that is not pressed here` and `a bar of the chart, the only control of its page beside the way back`.
With a `picture` in the place of the word, the page compiled and showed the image; the browser tests were not run.

## Motion & Micro-interaction

Two things move, and both answer an action of the reader.
The background of a button changes over `--time-answer` when the pointer enters it, and the loading indicator turns while a request runs.
Under `prefers-reduced-motion: reduce` the duration is zero and the indicator stands still.

A patch from a feed is not animated: the new content replaces the old at once.
A new motion gets a duration with a name in `scale.css` and a value of zero in the reduced-motion block there.

## Voice & Content Strategy

The pages speak in complete, plain sentences that say what is so and what to do next.
There are no exclamation marks and no apologies.

- **Capitalization.** Sentence case everywhere: "To-do list", "Clear completed", "Who may do what".
- **Controls.** A button is a verb for what it does: "Add", "Start", "Stop", "Delete", "Sign out". No button says "OK" or "Submit". A link is the name of its target: "Data", "All runs", "Chart of days". The link to a computed table, "Look at it", is the exception.
- **States.** A state is a word or a clause, in lower case, beside the thing: "waits for its start", "runs", "stopped".
- **Titles.** A handler passes a title that says what the page is, and `base_layout` appends " · ironstar". The `h1` says the same.
- **Dates and numbers.** A date is `YYYY-MM-DD`; a time adds `HH:MM UTC`, as in "Brought in: 2026-12-29 16:46 UTC." A number is shown as it is stored, without rounding and without grouping of digits. A unit stands once, in the head of the column, never in each cell. A count has its noun: "3 rows", "1 item left".
- **Identifiers.** A checksum, an identifier or the name of a setting is in `code`.

### Refusals and failures

A refusal speaks in the terms of the domain, without an HTTP status and without the name of an error.
A failed run reads "failed: the data cannot be read"; the clause is the `Display` of the domain's `Failure`, written to follow "failed: ".
A table that cannot be charted reads "There is no chart of days: it has no column of numbers beside its key."

For a request that Datastar sends, the notice says one of five sentences.
The browser chooses it from what happened to the request, whichever control sent it.

| What happened | Sentence |
|---|---|
| a command, the request of the chart or the feed is answered 401 | "You are signed out. Load the page again." |
| a command, the request of the chart or the feed is answered another status below 500 | "The server refused this, and nothing was changed. Look at what you have entered, or load the page again." |
| a command, or the request of the chart, is answered 500 or above | "This did not work: there was an error in the server. Load the page again to see what was done." |
| a command, or the request of the chart, gets no answer, and Datastar is retrying | "The server does not answer. Trying again." |
| a command, or the request of the chart, gets no answer, and Datastar has given up | "The server does not answer. Load the page again to see what was done." |
| the feed is away: its connection broke or ended, or it was answered 500 or above | "The server does not answer. Trying again.", until the feed brings something again |

While the feed is away, its sentence stands in the place of any other, and what became of a command is said when the feed is back.

### Empty, unknown and missing

An empty page says what is missing and what brings it.
`/data` without data reads "No data may be used yet. The description of ironstar says how to bring in a first table."
`/runs` without data reads "No data may be used yet, so no run can start." and links to `/data`.
The three pages of figures have a line above the figures while their dataset is being brought in, "The dataset chemostat is being brought in, attempt 2 of 3, since 2026-12-29 16:45 UTC.", and when that has failed, with the reason and the time.
`arriving` in `figures.rs` renders it, for the page and for the feed; without figures the page has the line and the links to the other two.
When the dataset is there, the feed has the page load anew, since the figures are drawn by the server.

"Not known" and "none" are different statements, and the domain types keep them apart.
A license is `Option<License>`, where `License::NoneStated` means that the source states no terms and `None` means that nobody looked; the page says "none stated" or "not looked at".
A unit is `Option<InUnit>` in the same way, and the page says "none" or "not known".
Nothing unknown is filled in or guessed: what the analysis program did not say is reported as "The worker did not say its name."

## Components

`@crates/ironstar/web/parts.html` shows the blocks and the unclassed elements in their states, for whoever changes a sheet; the `@` makes the path a reference that design.md tools resolve from the folder of this file.
Run `bun run build:css` in `crates/ironstar/web` and open it.
It is kept by hand.

| Class | Is |
|---|---|
| `.button` | a button, outlined; with `.filled` for what the page is for, with `.small` to fit a row of a list |
| `.field` | a label with its words above its field |
| `.notice` | the banner for a failed request |
| `.selection-feedback` | the words for the selected bar beside a chart |
| `.spinner` | the turning arc of the loading indicator |
| `.failed` | red, added to the word for a failure |
| `.text-2` | muted text said about something |
| `.text-strikethrough` | a finished entry |
| `.number`, in `page.css` | a cell or column of numbers |

### From a domain type to a part of a page

The list of runs is the example.

1. The domain crate defines the state. `Run` in `crates/ironstar-run/src/run.rs` is the state of the run Decider: `Absent`, `Waiting`, `Running`, or `Ended` with an `Outcome`.
2. A query builds the read model. `Runs::all` in `crates/ironstar/src/application/runs.rs` folds the events into one `Shown { run, input, state }` per run.
3. A function turns the state into a view model. `drawn` in `runs.rs` is a `match` that names every variant and returns the words, whether the run failed, and the one control the state allows.
4. A template renders it. `shown` writes `ul#runs`, for the first response and for every patch.

| State | Words | Control |
|---|---|---|
| `Waiting`, cancellation not asked | waits for its start | button "Stop" |
| `Running`, cancellation not asked | runs | button "Stop" |
| `Waiting` or `Running`, cancellation asked | stops after this attempt | none |
| `Ended`, finished with a count | 3 rows | none |
| `Ended`, finished with a table | a table with 3 rows | link "Look at it" |
| `Ended`, failed | failed: the data cannot be read, in red | none |
| `Ended`, canceled | stopped | none |
| `Absent` | the run is not listed | |

When a variant is added to the state of a run, to its outcome, or to the question a run asks, `runs.rs` does not compile until `drawn` and `shown` give it words.
The compiler also asks for it in `data.rs` for the kind of a column, its unit and the license, and in `chart.rs` for the kind of a column.
It holds for the templates only, and only while nobody writes a `_ =>` arm in such a `match`; no lint forbids one.
In the domain crates several folds do end in such an arm, so a new event compiles there without a decision; [`crates/README.md`](crates/README.md#making-a-change) says what else a new variant, field or event needs, in the specification and for events that are already stored.

No test renders every variant, so the words for a new state are checked by whoever reviews the change.

### Controls

A control that could only be refused is not shown.
The server decides this from the state, so the HTML a page receives contains exactly the actions that are possible, which is the hypermedia constraint known as HATEOAS.
"Stop" is there while a run waits or runs and nobody has asked to stop it; "Clear completed" while something is completed; the form that starts a run while there is a dataset to run on.
`blocks.css` has rules for `:disabled`, and no template writes a disabled control.

- **Fields.** A `label` contains its field, so pressing the words focuses it. A field has a border in `--color-text-muted`, which keeps it visible on both surfaces.
- **Loading indicator.** `loading_spinner(signal)` beside the control, and `data-indicator` with the same signal on the element that sends.
- **Focus.** `:focus-visible` draws an outline in `--color-here` around whatever has the keyboard focus. Every control except a bar of the chart is a native element, so the keyboard reaches them and a screen reader names them.
- **Notice.** `notice()` is in every page and listens to every request Datastar sends. It has `role="alert"`, so that a screen reader announces it.

A new part is written in `maud!`, where `(value)` escapes a value that comes from data.
The helpers `button`, `text_field`, `checkbox` and `loading_spinner` in `components.rs` escape their words; what is passed as `extra_attrs` they write as it is, so it holds only attributes that stand in the code.

### Tables

`page.css` styles `table` without a class: a rule under the head, hairlines between the rows, no vertical lines and no shading.
A table is as wide as its content and not as wide as the column, so the eye does not cross a gap in every row.
`table` in `runs.rs` is the template for a table of data, and it follows these rules.

- **Unit.** The head of a column is its name and then its unit in muted parentheses: "count (things)". Where the unit is not known, the head is the name only. No unit is guessed.
- **Numbers.** A column is numeric when every value in it is a JSON number or missing, not when its values look like numbers: a code made of digits is text. A numeric column gets `.number`.
- **Missing values.** A missing value is an empty cell, never a zero or a placeholder.
- **Part of the rows.** A table that shows a part of its rows says how many there are and that they come in no particular order: "100 of 2314 rows, in no particular order:". `/runs/{run}` shows at most 100.
- **Wide tables.** The table stands in a `div` with the class `.wide`, `role="region"`, a name and `tabindex="0"`: it scrolls sideways by itself, also with the keyboard, and the page does not.
- **Provenance.** Origin, date of download, license and the person to ask stand on the page beside the data, with the SHA-256 of the file and of the program that read it. `origin` in `data.rs` renders them, and a page that shows data calls it. The domain enforces the facts behind it: no version of a dataset is admitted whose description lacks any of them, or a unit or a meaning for a column ([`crates/ironstar-run/README.md`](crates/ironstar-run/README.md)).

### Charts

There are four kinds: the bar chart of `/charts/{data}`, the lines and points of `/dashboard`, and the bundles of lines of `/dashboard/pairs` and `/dashboard/disturbed`.
What these pages share, such as the links between them and the way a range of numbers is written, is in `figures.rs`.

`Lines`, `Points` and `Bundles` in `plot.rs` draw the answer of an SQL query over a numeric horizontal axis, and these are their rules.

- **One scale for what is compared.** `common_ends` gives all figures beside each other the same ends, and every axis begins at zero, except the logarithmic one of `Bundles`, which lies between two powers of ten. A figure whose own course matters more, like the large one, gets ends of its own and says so by standing apart.
- **Two units.** Each value column has a grid of its own, below each other over one horizontal axis. There is never a second scale on one grid.
- **Missing values.** A line breaks at a missing value, and also where the step is more than three times the usual one. Every measured value has a small dot, so what the line only joins can be told from what was counted.
- **Color.** A line has the color of its place, and the name of its axis says the same without color. Points are gray.
- **Several lines on one grid.** `Bundles` draws one line for each bottle. The lines of one species share color and stroke, solid for the first and dashed for the second, and the caption has a piece of that line before each name.
- **Zero and no count.** A logarithmic axis has no place for either. Both break the line and leave a short stroke at the foot, and two species without a count on one day have their strokes beside each other; the page says which it is, and so does the figure at the pointer.
- **A line to compare with.** `Bundles` can draw one more column as a pale line without points, one for each species, in its color and stroke. On `/dashboard/pairs` it is the median of the species alone, on `/dashboard/disturbed`, in the figure of the press, that of the undisturbed flasks.
- **Shaded days.** `Bundles` can shade the days on which something was done. The heading of the figure says what it was, and so does the text alternative.
- **Numbers in the text.** The sentence or the small table below the figures takes its numbers from a query, which stands below it, and a test compares them with values computed apart from the program.
- **The query.** Below each figure stands the SQL it was drawn from; where one query answers for many figures, it stands once below them.
- **No signals.** The option stands in the attribute `option` of the element, because the version of a dataset never changes. So any number of figures can stand on one page.

The rest of this section is about the bar chart.
`drawn` in `chart.rs` decides whether a table can be drawn: it needs a key of one column and at least one numeric column beside it.
Where it cannot, `/data` offers no link to a chart, and the chart page says why in words.
`BarChartTransformer` builds the ECharts option: the key column becomes a category axis in the order of the key, and each numeric column becomes a series of bars.
`name_axes` in `chart.rs` then names the axes.

- **Unit.** The horizontal axis has the name of the key column with its unit. The vertical axis has the name and unit of the one column, or, with several columns of one unit, the unit.
- **Origin of the scale.** The value axis sets neither `min` nor `scale`, and ECharts then starts it at zero, which bars need because their length is the value.
- **Missing values.** A missing value is `null` in the series, and ECharts draws no bar for it.
- **Selection.** A pressed bar is repeated in words with its unit: "Selected: 2: 200 things". The selection exists only in the browser.
- **Provenance.** The section "Where the data come from" stands under the chart, for the version whose values are drawn.
- **Names of series.** One series needs no legend, because the axis names it. Several are better named at their bars than in a legend.

Drawing needs script, so the chart is a custom element, `ds-echarts`, in `crates/ironstar/web/components/ds-echarts.ts`.
It is a [Lit](https://lit.dev) element around ECharts, the only web component, and only the chart page and the three pages of the dashboard load its script, `bundle.js`.

- It renders into the light DOM, so the page's typeface reaches it, and it passes that typeface to ECharts.
- The server writes it with `data-ignore-morph`.
- Data go in through the attribute `option`, which `data-attr:option` fills from the signal `$chartOption`. The server sets that signal with a `datastar-patch-signals` event, the one place where it sets a signal.
- Events come out as bubbling `CustomEvent`s such as `chart-click`, which the page handles with `data-on:chart-click` and keeps in `$selected`. `$loading` and `$error` hold the state of the one request.

## Known weaknesses

Each of these was read in the source.
"No" means that it breaks the rule named and should be repaired, not repeated, in a new page; "yes" means that it breaks none of the four rules and may be copied until the stated limit is reached.
What an entry says about Datastar's morph or about ECharts was not run in a browser.

### Against the first rule, true about the data

| Weakness | Place | Copy it? |
|---|---|---|
| Columns of different units share one vertical axis, so their bars are compared on a scale that fits neither. The axis then has no name, and each series carries its unit in its own name. | `name_axes` in `chart.rs` | no |
| A key that is missing from the rows, such as a day without a row, leaves no gap on the axis. | the category axis in `bar_chart_transformer.rs` | no |
| `/runs/{run}` names the version of its input and the checksum of the program that computed the table, and shows neither the origin, license and contact of the input nor a link to `/data`. | `computed_page` in `runs.rs` | no |
| Every row is drawn, up to 10,000; a longer table gives an error in the place of the chart. | `chart_option` in `chart.rs` | yes, while the tables are short |

### Against the second rule, true about what is happening

| Weakness | Place | Copy it? |
|---|---|---|
| The notice cannot say why a command was refused. Datastar reports the status of a failed request and not its body, so the reason the server gives, such as an empty text, does not reach the reader. | `notice()` in `layout.rs` | no |
| When `/todos` cannot be loaded, the browser shows the JSON of the API error. `/data`, `/charts/{data}`, `/runs` and `/runs/{run}` answer a bare status, and an unknown run the plain text "there is no such run". | `todo_page_handler` in `todo.rs`, `data.rs`, `chart.rs`, `runs.rs` | no |
| The chart page passes some internal error texts through unchanged, such as "empty result set". | `chart_option` in `chart.rs` | no |
| Every refusal on the sign-in pages, except the missing right to use ironstar, stands under the heading "Not signed in", also one with another cause. | `crates/ironstar-door/src/pages.rs` | no |
| A connection that is lost without being closed, as after a change of the network, is not noticed. The page can go on showing old data without saying so, until its tab is hidden and shown again or the page is loaded again ([`docs/running-ironstar.md`](docs/running-ironstar.md)). | `keep` in `layout.rs`; the feed | no |
| Open pages can use up the browser's connections. Every open page holds one for its feed, and in a debug build a second one for `/reload`; over HTTP/1.1 a browser opens about six to one host. With three windows of a debug build open, a press on a button sent nothing: the loading indicator was shown, and no request reached the server. HTTP/2 between browser and proxy lifts the limit ([`docs/running-ironstar.md`](docs/running-ironstar.md)). | every feed; `/reload` in `base_layout` | no; serve over HTTP/2 |

### Against the third rule, usable by everybody

| Weakness | Place | Copy it? |
|---|---|---|
| The chart's text alternative is a sentence with the first ten keys (`in_words`); the page has no table of the values, and a bar can be selected only with a pointer. | `chart.rs`, `chart_templates.rs` | no |
| A finished to-do entry is said by its ticked checkbox and by struck-through, muted text, not by a word. | `todo_item` in `todo_templates.rs` | yes, where a checkbox says the state; a state without one needs its word |

### Others

| Weakness | Place | Copy it? |
|---|---|---|
| `parts.html` shows disabled buttons, which no page renders, and nothing compares it with the templates. | `crates/ironstar/web/parts.html` | no |

## What does not exist

Somebody who looks for one of these will not find it, and no rule above decides how it should look.

- Paging, sorting and filtering of a list or a table.
- A confirmation or an undo. "Delete" and "Clear completed" act at once.
- A form with several fields whose refusal is shown beside the field.
- A chart other than bars, a second chart on a page, a table that a feed patches, and a logo on a page; the sections above say how far the source goes for each.
- A switch between the light and the dark scheme.

## What nothing checks

- The contrast of the palette, in either scheme, apart from the chart's title.
- That a font loads, or that it has tabular figures.
- How a page looks: no test compares screenshots.
- Accessibility: no automated audit runs, and no test uses a screen reader or looks at the focus outline.
- A page with JavaScript switched off.
- What ECharts draws for a `null`, and where its value axis starts; the tests look at the option.
- That `parts.html` shows what the templates render.
- The words for every variant of a state.
- `/data` and `/runs/{run}` in a browser, beyond a link that leads to `/data`, and of `/runs` everything but its feed; `crates/ironstar/tests/all/runs.rs` reads the two run pages over HTTP.
- The browser tests themselves: nothing formats, lints or type-checks the files in `e2e/`, and the check `ironstar-e2e` runs them in Chromium only.
