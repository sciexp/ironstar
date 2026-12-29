//! The datasets that come with the program are brought in while the server answers, also when it is
//! killed meanwhile.

#![expect(clippy::expect_used, reason = "tests")]

use std::time::Duration;

use ironstar::application::data::{DataLog, let_be_used};
use ironstar::application::ingestion::BUNDLED;
use ironstar::infrastructure::MIGRATIONS;
use ironstar_database::{Database, get};

use crate::runs::{Folder, Server};

pub const PAGES: [&str; 3] = ["/dashboard", "/dashboard/pairs", "/dashboard/disturbed"];

/// Each request with the types of its events, and how many versions may be used.
async fn log(database: &Database) -> (Vec<Vec<String>>, usize) {
    let sql = "SELECT aggregate_id, event_type FROM events
         WHERE aggregate_type = 'Ingestion' ORDER BY aggregate_id, id";
    let mut requests: Vec<(String, Vec<String>)> = Vec::new();
    for row in database.rows(sql, ()).await.expect("events") {
        let (id, kind): (String, String) =
            (get(&row, 0).expect("a name"), get(&row, 1).expect("a kind"));
        match requests.last_mut() {
            Some((last, kinds)) if *last == id => kinds.push(kind),
            _ => requests.push((id, vec![kind])),
        }
    }
    let sql = "SELECT id FROM events WHERE event_type = 'MayBeUsed'";
    let versions = database.rows(sql, ()).await.expect("events").len();
    (
        requests.into_iter().map(|(_, kinds)| kinds).collect(),
        versions,
    )
}

const WHOLE: [&str; 3] = ["Requested", "Started", "Ended"];
const TABLES: [&str; 3] = ["algae_pairs-1", "chemostat-1", "disturbances-1"];

async fn is_whole(folder: &Folder) {
    let (requests, versions) = log(&folder.database().await).await;
    assert_eq!(requests, [WHOLE; 3]);
    assert_eq!(versions, 3);
    let mut tables = folder.tables().await.names().await.expect("names");
    tables.sort();
    assert_eq!(tables, TABLES);
}

/// Each page has its figures, and nothing goes on.
async fn all_there(server: &Server) {
    for path in PAGES {
        server.shows(path, "Brought in: ").await;
        // The version of an older installation is there while the request looks for it.
        for tried in 0.. {
            let page = server.page(path).await;
            assert!(page.contains("<ds-echarts"), "{page}");
            if !page.contains("is being brought in") {
                assert!(!page.contains("could not be brought in"), "{page}");
                break;
            }
            assert!(tried < 600, "{page}");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
}

/// Killed as soon as it listens, while it makes the first table, and when the last one is there.
/// How far the log is then differs from time to time, and it has to come out the same.
#[tokio::test]
async fn a_server_that_is_killed_while_its_datasets_come_in_has_each_of_them_once() {
    let folder = Folder::empty();
    drop(folder.start());
    for there in [1, 3] {
        let server = folder.start();
        for tried in 0.. {
            // Each table has a folder that ends with its name.
            let all = std::fs::read_dir(folder.0.join("tables")).expect("the folder");
            let names = all.filter_map(|entry| entry.ok()?.file_name().into_string().ok());
            let made = names.filter(|name| TABLES.iter().any(|table| name.ends_with(table)));
            if made.count() >= there {
                break;
            }
            assert!(tried < 12_000, "no table is made");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        drop(server);
    }
    let server = folder.start();
    all_there(&server).await;
    drop(server);
    is_whole(&folder).await;

    // Nothing is to be done at the next start.
    let server = folder.start();
    all_there(&server).await;
    drop(server);
    is_whole(&folder).await;
}

#[tokio::test]
async fn beside_signing_in_the_datasets_come_in_when_it_is_set() {
    let folder = Folder::empty();
    let secret = folder.0.join("secret");
    std::fs::write(&secret, "a secret").expect("written");
    // While it runs, the file is its own. So it is stopped before each look, and goes on after it.
    // On a loaded machine it needs longer, and too many stops end a request as failed.
    let look = async |setting: &str, seconds: u64| {
        let server = folder.start_with(|program| {
            program
                .env("IRONSTAR_ADDRESS", "https://ironstar.example.org")
                .env("IRONSTAR_SIGN_IN_SERVER", "https://auth.example.org")
                .env("IRONSTAR_SIGN_IN_CLIENT", "ironstar")
                .env("IRONSTAR_SIGN_IN_SECRET_FILE", &secret)
                .env("IRONSTAR_BUNDLED_DATASETS", setting)
        });
        tokio::time::sleep(Duration::from_secs(seconds)).await;
        drop(server);
        log(&folder.database().await).await
    };
    assert_eq!(look("no", 2).await, (Vec::new(), 0));
    let mut seconds = 2;
    while look("yes", seconds).await.1 < 3 {
        seconds *= 2;
        assert!(seconds < 100, "not all of them come in");
    }
    is_whole(&folder).await;
}

/// The run was saved by a program that knew no other work.
#[tokio::test]
async fn a_run_that_an_older_program_left_at_work_ends() {
    let folder = Folder::empty();
    let database = folder.database().await;
    let writing = database.write().await.expect("to write");
    let script = writing.script(include_str!("kept_run.sql")).await;
    script.expect("the file");
    let version = writing.script("PRAGMA user_version = 7").await;
    version.expect("as many as it has seen");
    writing.commit().await.expect("kept");
    drop(database);
    // The tables of that time are made again. What the log says of them stands in the file.
    let other = Database::in_memory().await.expect("a database");
    other.bring_up_to_date(&MIGRATIONS).await.expect("tables");
    let (tables, other) = (folder.tables().await, DataLog::new(other));
    for source in &BUNDLED {
        let set = (source.read)().expect("accepted");
        let version = let_be_used(&tables, &other, source.name, set.as_ref()).await;
        assert_eq!(version.expect("a table").version, 1);
    }

    // A trial brings the file up to date and leaves the run to the server.
    let version = async || {
        let database = folder.database().await;
        let rows = database.rows("PRAGMA user_version", ()).await;
        get::<i64>(rows.expect("rows").first().expect("a row"), 0).expect("a number")
    };
    let before = log(&folder.database().await).await;
    assert_eq!(version().await, 7);
    assert_eq!(folder.tries(), (true, String::new()));
    assert!(version().await > 7);
    assert_eq!(log(&folder.database().await).await, before);

    let server = folder.start();
    server.shows("/runs", "<span>1953 rows</span>").await;
    all_there(&server).await;
    drop(server);
    // Each dataset was asked for once, and the version of before was found.
    is_whole(&folder).await;
    let database = folder.database().await;
    let sql = "SELECT event_type FROM events WHERE aggregate_type = 'Run' ORDER BY id";
    let events = database.rows(sql, ()).await.expect("events");
    let events = events.iter().map(|row| get(row, 0).expect("a kind"));
    assert_eq!(events.collect::<Vec<String>>(), WHOLE);
}
