//! The Rust gives the same answer as the Lean on every case in `analytics-cases.jsonl`,
//! which `spec/lean/check.sh` compares with what the Lean prints.
//!
//! A case is commands with what each answered, or events in any order, and ends with the
//! state. A `history` is events and the ended queries that a page shows.

#![allow(clippy::panic, clippy::unwrap_used)]

use chrono::{DateTime, Utc};
use ironstar_analytics::catalog::{
    CatalogCommand, CatalogEvent, CatalogMetadata, CatalogRef, CatalogState, DatasetInfo,
    catalog_decider,
};
use ironstar_analytics::query_session::{
    QuerySessionCommand, QuerySessionEvent, QuerySessionState, QuerySessionStatus,
    query_session_decider,
};
use ironstar_analytics::views::{QueryOutcome, query_session_view};
use ironstar_analytics::{DatasetRef, QueryId, SqlQuery};
use ironstar_core::Decider;
use serde::Deserialize;
use uuid::Uuid;

type Words = Vec<String>;

#[derive(Deserialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
enum Answer {
    Wrote(Vec<Words>),
    Refused(String),
}

#[derive(Deserialize)]
struct Case {
    kind: String,
    #[serde(default)]
    commands: Vec<Words>,
    #[serde(default)]
    answers: Vec<Answer>,
    #[serde(default)]
    events: Vec<Words>,
    state: Vec<Words>,
}

fn at() -> DateTime<Utc> {
    DateTime::from_timestamp_millis(0).unwrap()
}

/// The identifiers of the Lean are short texts.
fn id(name: &str) -> QueryId {
    let mut bytes = [0; 16];
    for (to, from) in bytes.iter_mut().zip(name.bytes()) {
        *to = from;
    }
    QueryId::from_uuid(Uuid::from_bytes(bytes))
}

fn name(id: QueryId) -> String {
    let bytes = id.into_inner().into_bytes().into_iter();
    String::from_utf8(bytes.filter(|b| *b != 0).collect()).unwrap()
}

fn words<const N: usize>(all: [&str; N]) -> Words {
    all.map(str::to_owned).to_vec()
}

fn refs(all: &Words) -> Vec<&str> {
    all.iter().map(String::as_str).collect()
}

/// The first word of what `Debug` says: the name of the variant.
fn variant(kind: &impl std::fmt::Debug) -> String {
    let said = format!("{kind:?}");
    said.split([' ', '(']).next().unwrap_or_default().to_owned()
}

fn same<C, E: PartialEq, S, R>(
    decider: &Decider<'_, C, S, E, R>,
    command: fn(&[&str]) -> C,
    event: fn(&[&str]) -> E,
    say: fn(&S) -> Vec<Words>,
    refusal: fn(&R) -> String,
    case: &Case,
) -> bool {
    let mut state = (decider.initial_state)();
    let answered = case.commands.len() == case.answers.len()
        && case.commands.iter().zip(&case.answers).all(|(c, answer)| {
            match ((decider.decide)(&command(&refs(c)), &state), answer) {
                (Ok(events), Answer::Wrote(expected)) => {
                    for e in &events {
                        state = (decider.evolve)(&state, e);
                    }
                    events == expected.iter().map(|e| event(&refs(e))).collect::<Vec<_>>()
                }
                (Err(why), Answer::Refused(expected)) => refusal(&why) == *expected,
                _ => false,
            }
        });
    for e in &case.events {
        state = (decider.evolve)(&state, &event(&refs(e)));
    }
    answered && say(&state) == case.state
}

fn metadata(rest: &[&str]) -> CatalogMetadata {
    let datasets = rest.chunks(3).map(|info| match info {
        [name, tables, version] => DatasetInfo {
            name: (*name).to_owned(),
            table_count: tables.parse().unwrap(),
            schema_version: (*version).to_owned(),
        },
        _ => panic!("{info:?}"),
    });
    CatalogMetadata {
        datasets: datasets.collect(),
        last_refreshed: at(),
    }
}

fn catalog_command(w: &[&str]) -> CatalogCommand {
    match w {
        ["select", uri] => CatalogCommand::SelectCatalog {
            catalog_ref: CatalogRef::new(*uri).unwrap(),
            selected_at: at(),
        },
        ["refresh", rest @ ..] => CatalogCommand::RefreshCatalogMetadata {
            metadata: metadata(rest),
            refreshed_at: at(),
        },
        _ => panic!("{w:?}"),
    }
}

fn catalog_event(w: &[&str]) -> CatalogEvent {
    match w {
        ["selected", uri] => CatalogEvent::CatalogSelected {
            catalog_ref: CatalogRef::new(*uri).unwrap(),
            selected_at: at(),
        },
        ["refreshed", rest @ ..] => CatalogEvent::CatalogMetadataRefreshed {
            metadata: metadata(rest),
            refreshed_at: at(),
        },
        _ => panic!("{w:?}"),
    }
}

fn say_catalog(state: &CatalogState) -> Vec<Words> {
    match state {
        CatalogState::NoCatalogSelected => vec![],
        CatalogState::CatalogActive {
            catalog_ref,
            metadata,
        } => {
            let mut said = words([catalog_ref.as_str()]);
            for d in &metadata.datasets {
                said.extend(words([
                    &d.name,
                    &d.table_count.to_string(),
                    &d.schema_version,
                ]));
            }
            vec![said]
        }
    }
}

fn query_command(w: &[&str]) -> QuerySessionCommand {
    use QuerySessionCommand as C;
    match w {
        ["start", q, sql, dataset @ ..] => C::StartQuery {
            query_id: id(q),
            sql: SqlQuery::new(*sql).unwrap(),
            dataset_ref: dataset.first().map(|d| DatasetRef::new(*d).unwrap()),
            chart_config: None,
            started_at: at(),
        },
        ["begin", q] => C::BeginExecution {
            query_id: id(q),
            began_at: at(),
        },
        ["complete", q, rows, millis] => C::CompleteQuery {
            query_id: id(q),
            row_count: rows.parse().unwrap(),
            duration_ms: millis.parse().unwrap(),
            completed_at: at(),
        },
        ["fail", q, error] => C::FailQuery {
            query_id: id(q),
            error: (*error).to_owned(),
            failed_at: at(),
        },
        ["cancel", q, reason @ ..] => C::CancelQuery {
            query_id: id(q),
            reason: reason.first().map(|r| (*r).to_owned()),
            cancelled_at: at(),
        },
        ["reset"] => C::ResetSession { reset_at: at() },
        _ => panic!("{w:?}"),
    }
}

fn query_event(w: &[&str]) -> QuerySessionEvent {
    use QuerySessionEvent as E;
    match w {
        ["started", q, sql, dataset @ ..] => E::QueryStarted {
            query_id: id(q),
            sql: SqlQuery::new(*sql).unwrap(),
            dataset_ref: dataset.first().map(|d| DatasetRef::new(*d).unwrap()),
            chart_config: None,
            started_at: at(),
        },
        ["began", q] => E::ExecutionBegan {
            query_id: id(q),
            began_at: at(),
        },
        ["completed", q, rows, millis] => E::QueryCompleted {
            query_id: id(q),
            row_count: rows.parse().unwrap(),
            duration_ms: millis.parse().unwrap(),
            completed_at: at(),
        },
        ["failed", q, error] => E::QueryFailed {
            query_id: id(q),
            error: (*error).to_owned(),
            failed_at: at(),
        },
        ["cancelled", q, reason @ ..] => E::QueryCancelled {
            query_id: id(q),
            reason: reason.first().map(|r| (*r).to_owned()),
            cancelled_at: at(),
        },
        ["reset"] => E::SessionReset { reset_at: at() },
        _ => panic!("{w:?}"),
    }
}

fn say_question(query_id: QueryId, sql: &SqlQuery, dataset: Option<&DatasetRef>) -> Words {
    let mut said = words([&name(query_id), sql.as_str()]);
    said.extend(dataset.map(|d| d.as_str().to_owned()));
    said
}

fn say_completed(query_id: QueryId, rows: usize, millis: u64) -> Words {
    words([
        "completed",
        &name(query_id),
        &rows.to_string(),
        &millis.to_string(),
    ])
}

fn say_cancelled(query_id: QueryId, reason: Option<&String>) -> Words {
    let mut said = words(["cancelled", &name(query_id)]);
    said.extend(reason.cloned());
    said
}

fn say_query(state: &QuerySessionState) -> Vec<Words> {
    use QuerySessionStatus as S;
    let with = |first: &str, rest: Words| [words([first]), rest].concat();
    let status = match &state.status {
        S::Idle => words(["idle"]),
        S::Pending {
            query_id,
            sql,
            dataset_ref,
            ..
        } => with(
            "pending",
            say_question(*query_id, sql, dataset_ref.as_ref()),
        ),
        S::Executing {
            query_id,
            sql,
            dataset_ref,
            ..
        } => with(
            "executing",
            say_question(*query_id, sql, dataset_ref.as_ref()),
        ),
        S::Completed {
            query_id,
            row_count,
            duration_ms,
            ..
        } => say_completed(*query_id, *row_count, *duration_ms),
        S::Failed {
            query_id, error, ..
        } => words(["failed", &name(*query_id), error]),
        S::Cancelled {
            query_id, reason, ..
        } => say_cancelled(*query_id, reason.as_ref()),
    };
    vec![status, words([&state.query_count.to_string()])]
}

fn same_history(case: &Case) -> bool {
    let view = query_session_view();
    let page = case.events.iter().fold((view.initial_state)(), |page, e| {
        (view.evolve)(&page, &query_event(&refs(e)))
    });
    let count = |wanted: &str| {
        case.state
            .iter()
            .filter(|line| line.iter().any(|w| w == wanted))
            .count()
    };
    page.completed_count == count("completed")
        && page.failed_count == count("failed")
        && page.cancelled_count == count("cancelled")
        && page
            .query_history
            .iter()
            .map(|e| {
                let ending = match &e.outcome {
                    QueryOutcome::Completed {
                        row_count,
                        duration_ms,
                        ..
                    } => say_completed(e.query_id, *row_count, *duration_ms),
                    QueryOutcome::Failed { error, .. } => {
                        words(["failed", &name(e.query_id), error])
                    }
                    QueryOutcome::Cancelled { reason, .. } => {
                        say_cancelled(e.query_id, reason.as_ref())
                    }
                };
                [
                    say_question(e.query_id, &e.sql, e.dataset_ref.as_ref()),
                    ending,
                ]
                .concat()
            })
            .eq(case.state.iter().cloned())
}

#[test]
fn answers_as_the_lean() {
    let mut different = Vec::new();
    let mut compared = 0;
    for line in include_str!("analytics-cases.jsonl").lines() {
        compared += 1;
        let case: Case = serde_json::from_str(line).unwrap();
        let as_lean = match case.kind.as_str() {
            "catalog" => same(
                &catalog_decider(),
                catalog_command,
                catalog_event,
                say_catalog,
                |e| variant(e.kind()),
                &case,
            ),
            "querySession" => same(
                &query_session_decider(),
                query_command,
                query_event,
                say_query,
                |e| variant(e.kind()),
                &case,
            ),
            "history" => same_history(&case),
            other => panic!("{other}"),
        };
        if !as_lean {
            different.push(line);
        }
    }
    assert!(compared > 900, "only {compared} cases");
    let first: Vec<_> = different.iter().take(12).collect();
    assert!(
        different.is_empty(),
        "{} of {compared} differ, first: {first:#?}",
        different.len()
    );
}
