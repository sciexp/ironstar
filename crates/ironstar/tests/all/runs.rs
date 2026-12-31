//! A run that somebody asked for ends once, also when the server is killed while it works.

#![expect(clippy::expect_used, reason = "tests")]

use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use ironstar::application::data::{DataLog, let_be_used};
use ironstar::infrastructure::MIGRATIONS;
use ironstar_analytics_infra::{Limits, Tables};
use ironstar_database::{Database, get};
use serde_json::{Value, json};

use crate::days::{DAYS, days};

pub struct Folder(pub PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Folder {
    pub fn empty() -> Self {
        let name = format!("ironstar-killed-{}", uuid::Uuid::new_v4());
        let folder = Self(std::env::temp_dir().join(name));
        std::fs::create_dir_all(folder.0.join("tables")).expect("a folder");
        folder
    }

    /// With the table of three days, and a worker.
    async fn new() -> Self {
        let folder = Self::empty();
        let database = folder.database().await;
        database
            .bring_up_to_date(&MIGRATIONS)
            .await
            .expect("tables");
        let set = days("somebody").expect("a set");
        let (tables, log) = (folder.tables().await, DataLog::new(database));
        let allowed = let_be_used(&tables, &log, DAYS, &set).await;
        allowed.expect("a table");
        folder.write_worker();
        folder
    }

    pub async fn tables(&self) -> Tables {
        let tables = Tables::open(&self.0.join("tables"), Limits::default()).await;
        tables.expect("tables")
    }

    pub async fn database(&self) -> Database {
        let database = Database::open(&self.0.join("log.db")).await;
        database.expect("a database")
    }

    /// It brings back what it got. The first time it takes long, so that it still works when the
    /// next one has ended.
    fn write_worker(&self) {
        let at = self.0.display();
        let path = std::env::var("PATH").expect("a path");
        let text = format!(
            "#!/bin/sh\nPATH='{path}'\ncat > {at}/got-$$\n\
             if mkdir {at}/first 2> /dev/null; then sleep 4; fi\n\
             echo ended >> {at}/ended\nexec cat {at}/got-$$\n"
        );
        let worker = self.0.join("worker");
        std::fs::write(&worker, text).expect("written");
        let run = std::os::unix::fs::PermissionsExt::from_mode(0o700);
        std::fs::set_permissions(worker, run).expect("a program");
    }

    /// Whether the program can work with the data here, and what it says if not.
    pub fn tries(&self) -> (bool, String) {
        let tried = Command::new(env!("CARGO_BIN_EXE_ironstar"))
            .args(["try", "--local"])
            .env("IRONSTAR_DATABASE", self.0.join("log.db"))
            .env("IRONSTAR_DATA_DIR", self.0.join("tables"))
            .env("RUST_LOG", "off")
            .output()
            .expect("an end");
        let said = String::from_utf8_lossy(&tried.stderr).into_owned();
        (tried.status.success(), said)
    }

    pub fn start(&self) -> Server {
        self.start_with(|program| program.arg("--local"))
    }

    pub fn start_with(&self, how: impl FnOnce(&mut Command) -> &mut Command) -> Server {
        let port = TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr());
        let port = port.expect("a free port").port();
        let mut program = Command::new(env!("CARGO_BIN_EXE_ironstar"));
        let server = how(&mut program)
            .env("IRONSTAR_DATABASE", self.0.join("log.db"))
            .env("IRONSTAR_DATA_DIR", self.0.join("tables"))
            .env("IRONSTAR_WORKER", self.0.join("worker"))
            .env("IRONSTAR_PORT", port.to_string())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        let server = Server(server.expect("the program"), port);
        for _ in 0..600 {
            if TcpStream::connect(("127.0.0.1", port)).is_ok() {
                return server;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        unreachable!("it does not listen");
    }
}

pub struct Server(Child, u16);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Server {
    async fn ask(&self, body: Value) -> String {
        let to = format!("http://127.0.0.1:{}/runs/api", self.1);
        let answer = reqwest::Client::new().post(to).json(&body).send().await;
        let answer = answer.expect("an answer").error_for_status();
        let answer: Value = answer.expect("accepted").json().await.expect("its name");
        let name = answer.get("id").and_then(Value::as_str);
        name.expect("its name").to_owned()
    }

    pub async fn page(&self, path: &str) -> String {
        let page = reqwest::get(format!("http://127.0.0.1:{}{path}", self.1)).await;
        page.expect("a page").text().await.expect("its text")
    }

    async fn until(&self, words: &str) {
        self.shows("/runs", words).await;
    }

    pub async fn shows(&self, path: &str, words: &str) {
        for _ in 0..600 {
            if self.page(path).await.contains(words) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        unreachable!("no {words:?} in {}", self.page(path).await);
    }
}

#[tokio::test]
async fn a_killed_server_takes_its_runs_up_again() {
    let folder = Folder::new().await;
    let server = folder.start();
    let count = server.ask(json!({ "data": "days@1", "seconds": 2 })).await;
    let compute = json!({ "data": "days@1", "question": "compute" });
    let compute = server.ask(compute).await;
    server.until("<span>runs</span>").await;
    while !folder.0.join("first").exists() {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    drop(server);
    let ended = || std::fs::read_to_string(folder.0.join("ended")).unwrap_or_default();
    assert_eq!(ended(), "", "it was killed too late");

    let server = folder.start();
    let counted = "<span>3 rows</span>";
    server.until(counted).await;
    let link = format!("/runs/{compute}");
    server.until(&link).await;
    // The program that the first server had begun ends too, and nobody takes what it brings.
    while ended().lines().count() < 2 {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let page = server.page("/runs").await;
    assert!(page.contains(&link) && page.contains(counted), "{page}");
    let table = server.page(&link).await;
    assert!(table.contains("The whole table, 3 rows"), "{table}");
    assert!(
        table.contains(r#"<td class="number">2</td><td class="number">200</td>"#),
        "{table}"
    );
    for path in crate::ingested::PAGES {
        server.shows(path, "Brought in: ").await;
    }
    drop(server);

    let database = folder.database().await;
    for run in [&count, &compute] {
        let sql = "SELECT event_type FROM events WHERE aggregate_id = ? ORDER BY id";
        let events = database.rows(sql, [run.as_str()]).await.expect("events");
        let events: Vec<String> = events
            .iter()
            .map(|row| get(row, 0).expect("a kind"))
            .collect();
        assert_eq!(events.len(), 3, "{events:?}");
    }
    let mut tables = folder.tables().await.names().await.expect("names");
    tables.sort();
    let run = format!("run-{compute}");
    assert_eq!(
        tables,
        [
            "algae_pairs-1",
            "chemostat-1",
            "days-1",
            "disturbances-1",
            run.as_str()
        ]
    );
}

/// A computation that brings the server down each time would do so for ever.
#[tokio::test]
async fn a_run_that_the_server_never_survives_ends_as_failed() {
    let folder = Folder::new().await;
    let server = folder.start();
    let run = server
        .ask(json!({ "data": "days@1", "seconds": 600 }))
        .await;
    drop(server);
    // Only a kill during the step counts, and a slow machine begins the step later. So the wait
    // before each kill grows until enough kills have counted.
    let mut waits = [1, 2, 4, 8].into_iter().flat_map(|seconds| [seconds; 15]);
    loop {
        let seconds = waits.next();
        let seconds = seconds.expect("the run was not given up after 60 starts");
        let server = folder.start();
        server.until("days, version 1").await;
        let given_up = server.until("it could not be carried on");
        let wait = Duration::from_secs(seconds);
        if tokio::time::timeout(wait, given_up).await.is_ok() {
            break;
        }
    }

    let database = folder.database().await;
    let sql = "SELECT event_type FROM events WHERE aggregate_id = ? ORDER BY id";
    let events = database.rows(sql, [run.as_str()]).await.expect("events");
    assert_eq!(events.len(), 3, "asked for, begun, ended");
}
