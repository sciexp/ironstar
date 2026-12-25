//! A workflow begins with what asked for it, and ends once, whatever happens to the program.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::panic_in_result_fn,
    reason = "tests"
)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ironstar_database::{Database, get};
use ironstar_workflow::{Place, WORKFLOWS_MIGRATION_SQL, Workflows, start_in};
use serde_json::{Value, json};
use tokio::time::sleep;

struct File(PathBuf);

impl File {
    fn new() -> Self {
        let name = format!("ironstar-carry-{}.db", uuid::Uuid::new_v4());
        Self(std::env::temp_dir().join(name))
    }

    async fn open(&self) -> Database {
        let database = Database::open(&self.0).await.unwrap();
        let tables = [WORKFLOWS_MIGRATION_SQL, "CREATE TABLE asked (name TEXT)"];
        database.bring_up_to_date(&tables).await.unwrap();
        database
    }
}

impl Drop for File {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
        let _ = std::fs::remove_file(self.0.with_added_extension("wal"));
    }
}

type Done = Arc<Mutex<Vec<String>>>;

/// Three steps, each of which writes down that it began and that it ended.
async fn step(done: Done, place: Place, long: Duration) -> Result<Option<Value>, String> {
    let n = place.memory.as_ref().and_then(Value::as_u64).unwrap_or(0) + 1;
    let name = place.work.as_str().unwrap().to_owned();
    done.lock().unwrap().push(format!("{name} {n} begins"));
    sleep(long).await;
    done.lock().unwrap().push(format!("{name} {n} ends"));
    Ok((n < 3).then_some(json!(n)))
}

async fn until(done: &Done, line: &str) {
    for _ in 0..200 {
        if done.lock().unwrap().iter().any(|l| l == line) {
            return;
        }
        sleep(Duration::from_millis(50)).await;
    }
    panic!("no {line:?} in {:?}", done.lock().unwrap());
}

async fn ask(database: &Database, name: &str, save: bool) {
    let writing = database.write().await.unwrap();
    writing
        .change("INSERT INTO asked VALUES (?)", [name])
        .await
        .unwrap();
    start_in(&writing, name, &name).await.unwrap();
    if save {
        writing.commit().await.unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_workflow_begins_only_with_what_asked_for_it() {
    let file = File::new();
    let database = file.open().await;
    let done = Done::default();
    let to = Arc::clone(&done);
    let workflows = Workflows::carry_on(database.clone(), move |place| {
        step(Arc::clone(&to), place, Duration::ZERO)
    });
    let workflows = workflows.await.unwrap();
    ask(&database, "undone", false).await;
    ask(&database, "saved", true).await;
    until(&done, "saved 3 ends").await;
    sleep(Duration::from_millis(300)).await;
    workflows.stop().await;
    let done = done.lock().unwrap().join(", ");
    let all =
        "saved 1 begins, saved 1 ends, saved 2 begins, saved 2 ends, saved 3 begins, saved 3 ends";
    assert_eq!(done, all);
    let asked = database.rows("SELECT name FROM asked", ()).await.unwrap();
    assert_eq!(asked.len(), 1);
    assert_eq!(get::<String>(&asked[0], 0).unwrap(), "saved");
}

/// What was locked by the program before is free at once, and not after half a minute.
#[tokio::test(flavor = "multi_thread")]
async fn the_next_program_goes_on_with_the_step_that_was_broken_off() {
    let file = File::new();
    let done = Done::default();
    {
        let database = file.open().await;
        ask(&database, "long", true).await;
        let to = Arc::clone(&done);
        let workflows = Workflows::carry_on(database, move |place| {
            let second = place.memory == Some(json!(1));
            let long = if second { 60 } else { 0 };
            step(Arc::clone(&to), place, Duration::from_secs(long))
        });
        let workflows = workflows.await.unwrap();
        until(&done, "long 2 begins").await;
        workflows.stop().await;
    }
    let to = Arc::clone(&done);
    let workflows = Workflows::carry_on(file.open().await, move |place| {
        step(Arc::clone(&to), place, Duration::ZERO)
    });
    let workflows = workflows.await.unwrap();
    let begun = std::time::Instant::now();
    until(&done, "long 3 ends").await;
    assert!(begun.elapsed() < Duration::from_secs(5));
    workflows.stop().await;
    let done = done.lock().unwrap();
    let count = |line: &str| done.iter().filter(|l| *l == line).count();
    assert_eq!((count("long 1 begins"), count("long 1 ends")), (1, 1));
    assert_eq!((count("long 2 begins"), count("long 2 ends")), (2, 1));
    assert_eq!((count("long 3 begins"), count("long 3 ends")), (1, 1));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_step_that_cannot_be_done_is_done_again() {
    let file = File::new();
    let database = file.open().await;
    let tries = Arc::new(AtomicU32::new(0));
    let count = Arc::clone(&tries);
    let workflows = Workflows::carry_on(database.clone(), move |place: Place| {
        let first = count.fetch_add(1, SeqCst) == 0;
        async move {
            assert_eq!(place.work, json!("again"));
            if first {
                Err("the log is away".into())
            } else {
                Ok(None)
            }
        }
    });
    let workflows = workflows.await.unwrap();
    ask(&database, "again", true).await;
    for _ in 0..200 {
        if tries.load(SeqCst) == 2 {
            break;
        }
        sleep(Duration::from_millis(50)).await;
    }
    sleep(Duration::from_millis(500)).await;
    workflows.stop().await;
    assert_eq!(tries.load(SeqCst), 2);
}
