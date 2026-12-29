//! One program has the database. A second start is refused, and the commands ask the first.

#![expect(clippy::expect_used, reason = "tests")]

use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::PathBuf;
use std::process::{Child, Command, Output, Stdio};
use std::time::Duration;

use ironstar::infrastructure::MIGRATIONS;
use ironstar_database::{Database, get};

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Folder {
    fn new() -> Self {
        let name = format!("ironstar-one-{}", uuid::Uuid::new_v4());
        let folder = std::env::temp_dir().join(name);
        std::fs::create_dir_all(folder.join("tables")).expect("a folder");
        Self(folder)
    }

    fn ironstar(&self, words: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ironstar"));
        command
            .args(words)
            .current_dir(&self.0)
            .env("IRONSTAR_DATABASE", "log.db")
            .env("IRONSTAR_DATA_DIR", "tables")
            .env("IRONSTAR_ENABLE_ZENOH", "false")
            .stdin(Stdio::null());
        command
    }

    fn says(&self, words: &[&str]) -> (bool, String) {
        let Output {
            status,
            stdout,
            stderr,
        } = self.ironstar(words).output().expect("an end");
        let said = [stdout, stderr].concat();
        (
            status.success(),
            String::from_utf8_lossy(&said).into_owned(),
        )
    }
}

struct Server(Child, u16);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn free_port() -> u16 {
    let port = TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr());
    port.expect("a free port").port()
}

fn start(folder: &Folder) -> Server {
    start_with(folder, &[])
}

fn start_with(folder: &Folder, settings: &[(&str, &str)]) -> Server {
    // A killed program leaves its socket, so the new one counts and not that there is one.
    let socket = || {
        let there = std::fs::metadata(folder.0.join("log.db.socket")).ok()?;
        Some((there.ino(), there.modified().ok()?))
    };
    let left = socket();
    let port = free_port();
    let server = folder
        .ironstar(&["--local"])
        .env("IRONSTAR_PORT", port.to_string())
        .envs(settings.iter().copied())
        .stdout(std::fs::File::create(folder.0.join("said")).expect("a file"))
        .stderr(Stdio::null())
        .spawn()
        .expect("the program");
    let mut server = Server(server, port);
    for _ in 0..600 {
        if TcpStream::connect(("127.0.0.1", port)).is_ok()
            && socket().is_some_and(|new| Some(new) != left)
        {
            return server;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let said = std::fs::read_to_string(folder.0.join("said"));
    unreachable!("it does not listen: {:?} {said:?}", server.0.try_wait());
}

async fn add(server: &Server, text: &str) {
    let answer = reqwest::Client::new()
        .post(format!("http://127.0.0.1:{}/todos/api", server.1))
        .json(&serde_json::json!({ "text": text }))
        .send()
        .await
        .expect("an answer");
    assert!(answer.status().is_success(), "{answer:?}");
}

#[tokio::test]
async fn every_page_says_on_top_what_the_setting_says() {
    let folder = Folder::new();
    let server = start_with(&folder, &[("IRONSTAR_NOTICE", "Only a <trial>.")]);
    for page in ["/", "/todos", "/runs"] {
        let asked = reqwest::get(format!("http://127.0.0.1:{}{page}", server.1)).await;
        let text = asked.expect("an answer").text().await.expect("a page");
        let at = text.find("Only a &lt;trial&gt;.").expect(page);
        assert!(at < text.find("<nav").expect("a way back"), "{page}");
    }
}

async fn events(folder: &Folder, copy: &str) -> i64 {
    let copy = Database::open(&folder.0.join(copy))
        .await
        .expect("the copy");
    let sql = "SELECT count(*) FROM events WHERE aggregate_type = 'Todo'";
    let rows = copy.rows(sql, ()).await.expect("rows");
    get(rows.first().expect("a row"), 0).expect("a number")
}

#[tokio::test]
async fn a_trial_refuses_what_this_version_cannot_work_with() {
    let folder = Folder::new();
    let (went, said) = folder.says(&["try", "--local"]);
    assert!(!went && said.contains("there is no"), "{said}");
    assert!(!folder.0.join("log.db").exists());

    drop(start(&folder));
    let (went, said) = folder.says(&["try", "--local"]);
    assert!(went, "{said}");
    // Nothing says who may come in, as at the start.
    assert!(!folder.says(&["try"]).0);

    let database = Database::open(&folder.0.join("log.db")).await.expect("it");
    let writing = database.write().await.expect("to write");
    let later = format!("PRAGMA user_version = {}", MIGRATIONS.len() + 1);
    writing.script(&later).await.expect("later");
    writing.commit().await.expect("kept");
    drop(database);
    let (went, said) = folder.says(&["try", "--local"]);
    assert!(!went, "{said}");
}

#[test]
fn a_setting_that_cannot_be_used_is_named_in_the_log() {
    let folder = Folder::new();
    let ended = folder
        .ironstar(&["copy", "none.db"])
        .env("IRONSTAR_WORKER", "./worker.py")
        .env("IRONSTAR_PORT", "many")
        .env("IRONSTAR_HOST", "here")
        .env("IRONSTAR_SHUTDOWN_TIMEOUT_SECS", "soon")
        .env("IRONSTAR_BUNDLED_DATASETS", "maybe")
        .env("RUST_LOG", "ironstar=warn")
        .env("NO_COLOR", "1")
        .output()
        .expect("an end");
    let said = String::from_utf8_lossy(&ended.stdout);
    for setting in [
        "IRONSTAR_WORKER is not the full path",
        "Invalid IRONSTAR_PORT",
        "Invalid IRONSTAR_HOST",
        "Invalid IRONSTAR_SHUTDOWN_TIMEOUT_SECS",
        "Invalid IRONSTAR_BUNDLED_DATASETS",
    ] {
        assert!(said.contains(setting), "{setting}: {said}");
    }
}

#[tokio::test]
async fn a_copy_changes_neither_the_original_nor_its_version() {
    async fn version(file: &std::path::Path) -> i64 {
        let database = Database::open(file).await.expect("the file");
        let rows = database.rows("PRAGMA user_version", ()).await;
        let rows = rows.expect("a version");
        get(rows.first().expect("a row"), 0).expect("a number")
    }
    let folder = Folder::new();
    let original = folder.0.join("log.db");
    let of_before = MIGRATIONS.get(..4).expect("four scripts");
    let database = Database::open(&original).await.expect("a file");
    let done = database.bring_up_to_date(of_before).await;
    done.expect("the tables of before");
    drop(database);

    let (done, said) = folder.says(&["copy", "before.db"]);
    assert!(done, "{said}");
    assert_eq!(version(&original).await, 4);
    assert_eq!(version(&folder.0.join("before.db")).await, 4);
}

#[tokio::test]
async fn the_commands_work_beside_a_server_and_without_one() {
    let folder = Folder::new();
    let (done, said) = folder.says(&["copy", "none.db"]);
    assert!(!done && said.contains("there is no log.db"), "{said}");
    let (done, said) = folder.says(&["end-sessions"]);
    assert!(!done && said.contains("there is no log.db"), "{said}");
    assert!(!folder.0.join("log.db").exists() && !folder.0.join("none.db").exists());

    let mut server = start(&folder);
    add(&server, "Bread").await;

    let socket = std::fs::metadata(folder.0.join("log.db.socket")).expect("the socket");
    assert_eq!(socket.permissions().mode() & 0o777, 0o600);

    let mut second = folder.ironstar(&["--local"]);
    second.env("IRONSTAR_PORT", free_port().to_string());
    let second = second.output().expect("an end");
    let said = String::from_utf8_lossy(&second.stderr);
    assert!(
        !second.status.success() && said.contains("another program has the database open"),
        "{said}"
    );
    let (done, said) = folder.says(&["end-sessions"]);
    assert!(
        !done && said.contains("another program has the database open"),
        "{said}"
    );

    let (done, said) = folder.says(&["copy", "first.db"]);
    assert!(done, "{said}");
    assert_eq!(events(&folder, "first.db").await, 1);
    let copy = std::fs::metadata(folder.0.join("first.db")).expect("the copy");
    assert_eq!(copy.permissions().mode() & 0o777, 0o600);
    let (done, said) = folder.says(&["copy", "first.db"]);
    assert!(!done && said.contains("exists already"), "{said}");

    add(&server, "Milk").await;
    server.0.kill().expect("killed");
    server.0.wait().expect("its end");
    // Its socket is still there, and nobody answers.
    assert!(folder.0.join("log.db.socket").exists());
    let (done, said) = folder.says(&["copy", "second.db"]);
    assert!(done, "{said}");
    assert_eq!(events(&folder, "second.db").await, 2);
    let (done, said) = folder.says(&["end-sessions"]);
    assert!(done, "{said}");

    // Somebody was killed before the copy was taken away, and a person keeps copies here too.
    let id = "0f8fad5b-d9cb-469f-a165-70867728950e";
    let left = [
        format!("log.db.copy-{id}"),
        format!("log.db.copy-{id}.unfinished"),
    ];
    let left = left.map(|name| folder.0.join(name));
    std::fs::write(&left[0], "a copy").expect("a copy is left");
    std::fs::create_dir(&left[1]).expect("a copy is begun");
    let kept = [
        "log.db.copy-before-upgrade",
        "log.db.copy",
        "log.db.copy-0f8fad5bd9cb469fa16570867728950e",
        "other.db.copy-0f8fad5b-d9cb-469f-a165-70867728950e",
    ];
    let kept = kept.map(|name| folder.0.join(name));
    for place in &kept {
        std::fs::write(place, "a person's copy").expect("a copy is kept");
    }
    let server = start(&folder);
    assert!(!left.iter().any(|place| place.exists()));
    for place in &kept {
        std::fs::remove_file(place).expect("it is still there");
    }
    add(&server, "Eggs").await;
    assert!(folder.says(&["copy", "third.db"]).0);
    assert_eq!(events(&folder, "third.db").await, 3);
    let left = std::fs::read_dir(&folder.0).expect("the folder");
    let left = left.filter_map(|e| e.ok()?.file_name().into_string().ok());
    let left: Vec<String> = left.filter(|n| n.starts_with("log.db.copy")).collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn the_setting_of_before_is_not_ignored() {
    let folder = Folder::new();
    let mut old = folder.ironstar(&["--local"]);
    old.env("IRONSTAR_DATABASE_URL", "sqlite:other.db?mode=rwc");
    let old = old.output().expect("an end");
    let said = String::from_utf8_lossy(&old.stderr);
    assert!(
        !old.status.success() && said.contains("IRONSTAR_DATABASE,"),
        "{said}"
    );
}

#[test]
fn it_starts_without_signing_in_only_when_asked_to() {
    let folder = Folder::new();
    let (done, said) = folder.says(&[]);
    assert!(!done && said.contains("ironstar --local"), "{said}");
    assert!(!folder.0.join("log.db").exists());

    // Nothing else is wrong with these settings before the file with the secret is read.
    let both = folder
        .ironstar(&["--local"])
        .env("IRONSTAR_ADDRESS", "https://ironstar.example.org")
        .env("IRONSTAR_SIGN_IN_SERVER", "https://auth.example.org")
        .env("IRONSTAR_SIGN_IN_CLIENT", "ironstar")
        .env("IRONSTAR_SIGN_IN_SECRET_FILE", "secret")
        .output()
        .expect("an end");
    let said = String::from_utf8_lossy(&[both.stdout, both.stderr].concat()).into_owned();
    assert!(
        !both.status.success() && said.contains("its settings are given"),
        "{said}"
    );
    assert!(!folder.0.join("log.db").exists());

    for words in [["--local", "copy"], ["end-sessions", "now"]] {
        let (done, said) = folder.says(&words);
        assert!(!done && said.contains("There is no command"), "{said}");
    }

    let open = folder
        .ironstar(&["--local"])
        .env("IRONSTAR_HOST", "0.0.0.0")
        .output()
        .expect("an end");
    let said = String::from_utf8_lossy(&[open.stdout, open.stderr].concat()).into_owned();
    assert!(
        !open.status.success() && said.contains("IRONSTAR_HOST"),
        "{said}"
    );
}
