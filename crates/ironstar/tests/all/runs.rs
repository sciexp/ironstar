//! A run that somebody asked for ends once, also when the server is killed while it works.

#![expect(clippy::expect_used, reason = "tests")]

use std::collections::HashMap;
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use ironstar::infrastructure::MIGRATIONS;
use ironstar::infrastructure::analytics::{Limits, NewColumn, Tables, Values, worker};
use ironstar_database::{Database, get};
use ironstar_predator_prey::{CHAINS, DRAWS, PARAMETERS, pelt_layout, years_21_file};
use serde_json::{Value, json};

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn column(name: &str, values: Values) -> NewColumn {
    NewColumn {
        name: name.into(),
        about: HashMap::new(),
        values,
    }
}

impl Folder {
    /// With invented counts for 1900 to 1920, and a program that fits.
    async fn new() -> Self {
        let name = format!("ironstar-killed-{}", uuid::Uuid::new_v4());
        let folder = Self(std::env::temp_dir().join(name));
        std::fs::create_dir_all(folder.0.join("tables")).expect("a folder");
        let counts = || Values::Decimal((1..=21).map(|n| Some(f64::from(n))).collect());
        let years = vec![
            column("year", Values::Whole((1900..=1920).collect())),
            column("hare", counts()),
            column("lynx", counts()),
        ];
        let tables = folder.tables().await;
        tables
            .create("years", HashMap::new(), years)
            .await
            .expect("a table");
        let database = folder.database().await;
        database
            .bring_up_to_date(&MIGRATIONS)
            .await
            .expect("tables");
        let event = json!({
            "type": "MayBeUsed", "data": "years", "table": 1,
            "description": {
                "owner": "somebody", "files": [years_21_file()], "layout": pelt_layout(),
            },
        });
        let sql = "INSERT INTO events (event_id, aggregate_type, aggregate_id, event_type, payload)
             VALUES (?, 'Data', 'years', 'MayBeUsed', ?)";
        let id = uuid::Uuid::new_v4().to_string();
        let wrote = database.change(sql, [id, event.to_string()]).await;
        wrote.expect("the log");
        folder.write_worker();
        folder
    }

    async fn tables(&self) -> Tables {
        let tables = Tables::open(&self.0.join("tables"), Limits::default()).await;
        tables.expect("tables")
    }

    async fn database(&self) -> Database {
        let database = Database::open(&self.0.join("log.db")).await;
        database.expect("a database")
    }

    /// The first time it takes long, so that it still works when the next one has ended.
    fn write_worker(&self) {
        let places: Vec<(u32, u32)> = (0..CHAINS)
            .flat_map(|chain| (0..DRAWS).map(move |draw| (chain, draw)))
            .collect();
        let whole = |of: fn(&(u32, u32)) -> u32| Values::Whole(places.iter().map(of).collect());
        let mut columns = vec![
            column("chain", whole(|p| p.0)),
            column("draw", whole(|p| p.1)),
            column("wrong_step", whole(|_| 0)),
        ];
        for (name, _) in PARAMETERS {
            columns.push(column(name, Values::Decimal(vec![Some(1.0); places.len()])));
        }
        let rows = worker::stream(HashMap::new(), columns).expect("a stream");
        std::fs::write(self.0.join("rows"), rows).expect("written");
        let at = self.0.display();
        let path = std::env::var("PATH").expect("a path");
        let text = format!(
            "#!/bin/sh\nPATH='{path}'\ncat > /dev/null\n\
             if mkdir {at}/first 2> /dev/null; then sleep 4; fi\n\
             echo ended >> {at}/ended\nexec cat {at}/rows\n"
        );
        let fit = self.0.join("fit");
        std::fs::write(&fit, text).expect("written");
        let run = std::os::unix::fs::PermissionsExt::from_mode(0o700);
        std::fs::set_permissions(fit, run).expect("a program");
    }

    fn start(&self) -> Server {
        let port = TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr());
        let port = port.expect("a free port").port();
        let server = Command::new(env!("CARGO_BIN_EXE_ironstar"))
            .env("IRONSTAR_DATABASE", self.0.join("log.db"))
            .env("IRONSTAR_DATA_DIR", self.0.join("tables"))
            .env("IRONSTAR_FIT", self.0.join("fit"))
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

struct Server(Child, u16);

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

    async fn page(&self) -> String {
        let page = reqwest::get(format!("http://127.0.0.1:{}/runs", self.1)).await;
        page.expect("a page").text().await.expect("its text")
    }

    async fn until(&self, words: &str) {
        for _ in 0..600 {
            if self.page().await.contains(words) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        unreachable!("no {words:?} in {}", self.page().await);
    }
}

#[tokio::test]
async fn a_killed_server_takes_its_runs_up_again() {
    let folder = Folder::new().await;
    let server = folder.start();
    let count = server.ask(json!({ "data": "years@1", "seconds": 2 })).await;
    let fit = server
        .ask(json!({ "data": "years@1", "until": 1916 }))
        .await;
    server.until("<span>runs</span>").await;
    while !folder.0.join("first").exists() {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    drop(server);
    let ended = || std::fs::read_to_string(folder.0.join("ended")).unwrap_or_default();
    assert_eq!(ended(), "", "it was killed too late");

    let server = folder.start();
    server.until("21 rows").await;
    let words = format!("4000 draws, 0 wrong steps, table run-{fit}");
    server.until(&words).await;
    // The program that the first server had begun ends too, and nobody takes what it brings.
    while ended().lines().count() < 2 {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let page = server.page().await;
    assert!(page.contains(&words) && page.contains("21 rows"), "{page}");
    drop(server);

    let database = folder.database().await;
    for run in [&count, &fit] {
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
    assert_eq!(tables, [format!("run-{fit}"), "years".into()]);
}
