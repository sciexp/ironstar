//! Carries workflows on, also after the program was killed.
//!
//! A workflow is a sequence of steps. What one step leaves behind is saved, and the next begins with
//! it. After a kill the workflow goes on with the step that had not ended, so a step can be
//! done more than once. duroxide does this; the caller of [`Workflows::carry_on`]
//! says what a step is.

// Whether a request can move between threads is asked through all layers of the database.
#![recursion_limit = "256"]

#[allow(
    clippy::as_conversions,
    clippy::indexing_slicing,
    reason = "duroxide counts without a sign and the database with one; as in duroxide's own store"
)]
mod store;

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use duroxide::providers::{Provider, ProviderAdmin};
use duroxide::runtime::registry::ActivityRegistry;
use duroxide::runtime::{Runtime, RuntimeOptions};
use duroxide::{ActivityContext, OrchestrationContext, OrchestrationRegistry};
use ironstar_database::{Database, DatabaseError, Writing};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use store::{WORKFLOWS_MIGRATION_SQL, WorkflowStore};

/// The names by which duroxide finds the code again. They stand in the database.
const WORKFLOW: &str = "steps";
const STEP: &str = "step";

/// How long until something that could not be done is tried again: a step, or telling of a workflow
/// that was given up.
const AGAIN: Duration = Duration::from_secs(5);

/// What a step begins with.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Place {
    /// What the workflow was asked for.
    pub work: Value,
    /// What the step before has left behind. Nothing before the first.
    pub memory: Option<Value>,
}

/// Writes the start of a workflow in a transaction of the caller. It begins when that is
/// saved, and never without it. A name is given once; that nobody uses it a second time is not
/// checked here.
///
/// # Errors
///
/// When it cannot be written.
pub async fn start_in(
    writing: &Writing<'_>,
    name: &str,
    work: &impl Serialize,
) -> Result<(), DatabaseError> {
    let place = serde_json::to_value(work)
        .and_then(|work| serde_json::to_string(&Place { work, memory: None }))
        .map_err(std::io::Error::from)?;
    WorkflowStore::start_in(writing, name, WORKFLOW, place).await
}

/// Those that are carried on by this program.
pub struct Workflows {
    runtime: Arc<Runtime>,
    store: Arc<WorkflowStore>,
    looks: tokio::task::JoinHandle<()>,
}

impl Workflows {
    /// Takes up every workflow that has not ended, and each that is started from now on.
    ///
    /// `at_once` is how many steps are done at the same time, of all workflows together. A step that
    /// takes long keeps its place until it ends, and those beyond the number wait.
    ///
    /// `step` does one step and answers what to remember, or nothing when it was the last. An
    /// error says that the step could not be done; it is done again, without limit.
    ///
    /// duroxide gives a workflow up whose step was begun more than ten times and never came to an
    /// answer, because the program was killed each time. An orderly [`Self::stop`] does not count.
    /// It also gives one up whose record it cannot read or write.
    /// Such a workflow never goes on. `given_up` is told what it was asked for, and says when that is
    /// taken care of. Until then it is told again, so it can be told twice.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub async fn carry_on<S, F, G, H>(
        database: Database,
        at_once: usize,
        step: S,
        given_up: G,
    ) -> Result<Self, DatabaseError>
    where
        S: Fn(Place) -> F + Send + Sync + 'static,
        F: Future<Output = Result<Option<Value>, String>> + Send + 'static,
        G: Fn(Value) -> H + Send + Sync + 'static,
        H: Future<Output = Result<(), String>> + Send + 'static,
    {
        let store = WorkflowStore::new(database);
        store.free_all().await?;
        let step = Arc::new(step);
        let steps = ActivityRegistry::builder()
            .register(STEP, move |_: ActivityContext, place: String| {
                let step = Arc::clone(&step);
                async move {
                    let place = serde_json::from_str(&place).map_err(|e| e.to_string())?;
                    let after = step(place).await?;
                    serde_json::to_string(&after).map_err(|e| e.to_string())
                }
            })
            .build();
        let workflows = OrchestrationRegistry::builder()
            .register(WORKFLOW, carry)
            .build();
        let store = Arc::new(store);
        let provider: Arc<dyn Provider> = Arc::<WorkflowStore>::clone(&store);
        let options = RuntimeOptions {
            worker_concurrency: at_once,
            ..RuntimeOptions::default()
        };
        let runtime = Runtime::start_with_options(provider, steps, workflows, options).await;
        let looks = tokio::spawn({
            let store = Arc::clone(&store);
            async move {
                let mut logged = HashSet::new();
                loop {
                    if let Err(error) = tell(&store, &given_up, &mut logged).await {
                        tracing::warn!(error, "Could not look for workflows that were given up");
                    }
                    tokio::time::sleep(AGAIN).await;
                }
            }
        });
        Ok(Self {
            runtime,
            store,
            looks,
        })
    }

    /// Lets go of everything. A step that has not ended soon is broken off, and is done again by
    /// the next program.
    pub async fn stop(self) {
        self.looks.abort();
        self.runtime.shutdown(Some(1000)).await;
        if let Err(error) = self.store.give_back().await {
            tracing::warn!(%error, "The steps that were broken off count as failed");
        }
    }
}

/// Tells of every workflow that duroxide has given up, and forgets it once that is taken care of.
/// The log names each one once in a program, however often it is told.
async fn tell<G, H>(
    store: &WorkflowStore,
    given_up: &G,
    logged: &mut HashSet<String>,
) -> Result<(), String>
where
    G: Fn(Value) -> H,
    H: Future<Output = Result<(), String>>,
{
    let said = |e: duroxide::providers::ProviderError| e.to_string();
    for name in store
        .list_instances_by_status("Failed")
        .await
        .map_err(said)?
    {
        let first = logged.insert(name.clone());
        let told = async {
            let (begun, why) = store.given_up(&name).await?;
            if first {
                tracing::error!(workflow = name, why, "A workflow was given up");
            }
            let place: Place = serde_json::from_str(&begun).map_err(|e| e.to_string())?;
            given_up(place.work).await
        };
        match told.await {
            Ok(()) => {
                let one = std::slice::from_ref(&name);
                store
                    .delete_instances_atomic(one, false)
                    .await
                    .map_err(said)?;
            }
            Err(error) if first => {
                tracing::warn!(
                    workflow = name,
                    error,
                    "Could not handle the failure of a workflow, trying again later"
                );
            }
            Err(_) => {}
        }
    }
    Ok(())
}

/// duroxide runs this from the beginning after every step, with the answers that are saved. So
/// nothing may stand here that could go another way the next time.
async fn carry(context: OrchestrationContext, begun: String) -> Result<String, String> {
    let mut place: Place = serde_json::from_str(&begun).map_err(|e| e.to_string())?;
    loop {
        let input = serde_json::to_string(&place).map_err(|e| e.to_string())?;
        let after = match context.schedule_activity(STEP, &input).await {
            Ok(after) => serde_json::from_str(&after).map_err(|e| e.to_string())?,
            Err(why) => {
                context.trace_warn(format!("A step is done again: {why}"));
                context.schedule_timer(AGAIN).await;
                // From here, so that what is saved does not grow with every time.
                return context.continue_as_new(input).await;
            }
        };
        let Some(memory) = after else {
            return Ok(String::new());
        };
        place.memory = Some(memory);
    }
}
