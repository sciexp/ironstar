//! Carries on what goes on when nobody waits for it: the runs, and the requests to bring in datasets.
//!
//! The database has one queue of workflows, so one runtime carries both kinds.

use ironstar_database::DatabaseError;
use ironstar_run::NotIngested;
use ironstar_workflow::{Place, Workflows};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;

use super::ingestion::{self, BUNDLED, Ingestions};
use super::runs::{self, Runs};

/// How many steps are done at once. Of each dataset that comes with the program one request at a time
/// has no end, so even when all of them take long, two places are left for runs.
const AT_ONCE: usize = 2 + BUNDLED.len();

/// What a workflow was started for. The names of the fields tell the two kinds apart, since the
/// workflows of runs were stored before there was a second kind.
#[derive(Deserialize)]
#[serde(untagged)]
enum Work {
    Ingestion(ingestion::Asked),
    Run(runs::Asked),
}

/// Carries on whatever has not ended, of whomever, and what is asked for from now on.
///
/// # Errors
///
/// When the log cannot be written.
pub async fn carry_on(runs: Runs, ingestions: Ingestions) -> Result<Workflows, DatabaseError> {
    let database = runs.log.database().clone();
    let (others, other_ingestions) = (runs.clone(), ingestions.clone());
    let step = move |Place { work, memory }: Place| {
        let (runs, ingestions) = (runs.clone(), ingestions.clone());
        async move {
            match serde_json::from_value(work).map_err(said)? {
                Work::Run(asked) => {
                    let (runs, run) = runs.whose(asked);
                    let memory = remembered(memory)?.unwrap_or_else(runs::Memory::fresh);
                    after(runs.step(&run, &memory).await)
                }
                Work::Ingestion(asked) => {
                    let memory = remembered(memory)?.unwrap_or_else(ingestion::Memory::fresh);
                    after(ingestions.step(&asked.ingestion, &memory).await)
                }
            }
        }
    };
    let given_up = move |work| {
        let (runs, ingestions) = (others.clone(), other_ingestions.clone());
        async move {
            match serde_json::from_value(work).map_err(said)? {
                Work::Run(asked) => {
                    let (runs, run) = runs.whose(asked);
                    runs.broken_off(&run).await.map_err(said)
                }
                Work::Ingestion(asked) => {
                    let ended = ingestions.end(&asked.ingestion, &NotIngested::BrokenOff);
                    ended.await.map_err(said)
                }
            }
        }
    };
    Workflows::carry_on(database, AT_ONCE, step, given_up).await
}

fn remembered<Memory: DeserializeOwned>(memory: Option<Value>) -> Result<Option<Memory>, String> {
    memory.map(serde_json::from_value).transpose().map_err(said)
}

fn after<Memory: Serialize, E: std::fmt::Display>(
    done: Result<Option<Memory>, E>,
) -> Result<Option<Value>, String> {
    let memory = done.map_err(said)?;
    memory.map(serde_json::to_value).transpose().map_err(said)
}

fn said(e: impl std::fmt::Display) -> String {
    e.to_string()
}
