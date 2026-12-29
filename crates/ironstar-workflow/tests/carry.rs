//! A workflow begins with what asked for it, and goes on after a stop and after a kill. One that is
//! given up is told of.

// Whether a request can move between threads is asked through all layers of the database.
#![recursion_limit = "256"]
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::panic_in_result_fn,
    reason = "tests"
)]

use std::future::{Ready, ready};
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

/// Writes down that a workflow was given up. A panic would be of no use here, because the task it
/// ends is one whose result nobody reads.
fn note_given_up(done: &Done) -> impl Fn(Value) -> Ready<Result<(), String>> + use<> {
    let done = Arc::clone(done);
    move |work| {
        done.lock().unwrap().push(format!("{work} is given up"));
        ready(Err("no workflow should be given up here".into()))
    }
}

fn assert_none_given_up(done: &Done) {
    let done = done.lock().unwrap();
    assert!(!done.iter().any(|l| l.ends_with("is given up")), "{done:?}");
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
    let workflows = Workflows::carry_on(
        database.clone(),
        2,
        move |place| step(Arc::clone(&to), place, Duration::ZERO),
        note_given_up(&done),
    );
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
        let workflows = Workflows::carry_on(
            database,
            2,
            move |place| {
                let second = place.memory == Some(json!(1));
                let long = if second { 60 } else { 0 };
                step(Arc::clone(&to), place, Duration::from_secs(long))
            },
            note_given_up(&done),
        );
        let workflows = workflows.await.unwrap();
        until(&done, "long 2 begins").await;
        workflows.stop().await;
    }
    let to = Arc::clone(&done);
    let workflows = Workflows::carry_on(
        file.open().await,
        2,
        move |place| step(Arc::clone(&to), place, Duration::ZERO),
        note_given_up(&done),
    );
    let workflows = workflows.await.unwrap();
    let begun = std::time::Instant::now();
    until(&done, "long 3 ends").await;
    assert!(begun.elapsed() < Duration::from_secs(5));
    workflows.stop().await;
    assert_none_given_up(&done);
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
    let done = Done::default();
    let workflows = Workflows::carry_on(
        database.clone(),
        2,
        move |place: Place| {
            let first = count.fetch_add(1, SeqCst) == 0;
            async move {
                assert_eq!(place.work, json!("again"));
                if first {
                    Err("the log is away".into())
                } else {
                    Ok(None)
                }
            }
        },
        note_given_up(&done),
    );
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
    assert_none_given_up(&done);
}

/// duroxide counts how often a step was fetched. An orderly stop is no reason to give it up.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_does_not_count_against_a_step() {
    let file = File::new();
    ask(&file.open().await, "long", true).await;
    for _ in 0..11 {
        let done = Done::default();
        let to = Arc::clone(&done);
        let workflows = Workflows::carry_on(
            file.open().await,
            2,
            move |place| step(Arc::clone(&to), place, Duration::from_secs(60)),
            note_given_up(&done),
        );
        let workflows = workflows.await.unwrap();
        until(&done, "long 1 begins").await;
        workflows.stop().await;
        assert_none_given_up(&done);
    }
    let done = Done::default();
    let to = Arc::clone(&done);
    let workflows = Workflows::carry_on(
        file.open().await,
        2,
        move |place| step(Arc::clone(&to), place, Duration::ZERO),
        note_given_up(&done),
    );
    let workflows = workflows.await.unwrap();
    until(&done, "long 3 ends").await;
    workflows.stop().await;
    assert_none_given_up(&done);
}

const TO_BE_KILLED: &str = "IRONSTAR_CARRY_TO_BE_KILLED";

/// The other program of the test below. It says that the step has begun, and stays in it.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "a_workflow_that_is_killed_again_and_again_is_given_up starts and kills it"]
async fn stays_in_the_first_step() {
    let path = std::env::var_os(TO_BE_KILLED).unwrap();
    let begun = PathBuf::from(&path).with_added_extension("begun");
    let database = Database::open(&PathBuf::from(path)).await.unwrap();
    let step = move |_| {
        std::fs::write(&begun, "").unwrap();
        std::future::pending::<Result<Option<Value>, String>>()
    };
    let too_early = |_| -> Ready<Result<(), String>> { std::process::exit(1) };
    let _workflows = Workflows::carry_on(database, 2, step, too_early)
        .await
        .unwrap();
    std::future::pending::<()>().await;
}

async fn kill_in_the_first_step(file: &File, times: u32) {
    let begun = file.0.with_added_extension("begun");
    for _ in 0..times {
        let mut other = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "stays_in_the_first_step", "--ignored"])
            .env(TO_BE_KILLED, &file.0)
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        for _ in 0..400 {
            if begun.exists() {
                break;
            }
            sleep(Duration::from_millis(25)).await;
        }
        other.kill().unwrap();
        other.wait().unwrap();
        std::fs::remove_file(&begun).unwrap();
    }
}

/// An orderly stop between the kills takes none of them back.
#[tokio::test(flavor = "multi_thread")]
async fn a_workflow_that_is_killed_again_and_again_is_given_up() {
    let file = File::new();
    ask(&file.open().await, "deadly", true).await;
    kill_in_the_first_step(&file, 5).await;
    let done = Done::default();
    let to = Arc::clone(&done);
    let workflows = Workflows::carry_on(
        file.open().await,
        2,
        move |place| step(Arc::clone(&to), place, Duration::from_secs(60)),
        note_given_up(&done),
    );
    let workflows = workflows.await.unwrap();
    until(&done, "deadly 1 begins").await;
    workflows.stop().await;
    assert_none_given_up(&done);
    kill_in_the_first_step(&file, 5).await;

    // The first time it cannot be taken care of, so the same program is told again after a while.
    // The next program is not told.
    let told: Arc<Mutex<Vec<Value>>> = Arc::default();
    for long in [13, 2] {
        let done = Done::default();
        let to = Arc::clone(&done);
        let tell = Arc::clone(&told);
        let workflows = Workflows::carry_on(
            file.open().await,
            2,
            move |place| step(Arc::clone(&to), place, Duration::ZERO),
            move |work| {
                let mut told = tell.lock().unwrap();
                told.push(work);
                ready(if told.len() == 1 {
                    Err("the log is away".into())
                } else {
                    Ok(())
                })
            },
        );
        let workflows = workflows.await.unwrap();
        sleep(Duration::from_secs(long)).await;
        workflows.stop().await;
        assert!(done.lock().unwrap().is_empty(), "it went on");
        assert_eq!(*told.lock().unwrap(), [json!("deadly"), json!("deadly")]);
    }
}

/// Longer than duroxide keeps the lock of a workflow, and than a connection waits for its turn.
#[tokio::test(flavor = "multi_thread")]
async fn a_database_that_is_busy_for_long_ends_no_workflow() {
    let file = File::new();
    let database = file.open().await;
    let done = Done::default();
    let to = Arc::clone(&done);
    let workflows = Workflows::carry_on(
        database.clone(),
        2,
        move |place| step(Arc::clone(&to), place, Duration::from_millis(300)),
        note_given_up(&done),
    );
    let workflows = workflows.await.unwrap();
    ask(&database, "patient", true).await;
    until(&done, "patient 1 begins").await;
    let writing = database.write().await.unwrap();
    sleep(Duration::from_secs(12)).await;
    drop(writing);
    for _ in 0..4 {
        if done.lock().unwrap().iter().any(|l| l == "patient 3 ends") {
            break;
        }
        sleep(Duration::from_secs(10)).await;
    }
    until(&done, "patient 3 ends").await;
    workflows.stop().await;
    assert_none_given_up(&done);
}
