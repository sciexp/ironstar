//! A second start of the program on the same port and the same log ends at once, and
//! leaves alone what the first one is doing.

#![expect(clippy::expect_used, reason = "tests")]

use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use ironstar::application::query_session::{handle_query_session_command, query_session_state};
use ironstar::domain::QuerySessionCommand;
use ironstar::infrastructure::event_bus::ZenohEventBus;
use ironstar::infrastructure::event_store::SqliteEventRepository;
use ironstar_analytics::{QueryId, SqlQuery};
use sqlx::sqlite::SqlitePoolOptions;

struct Program(Child);

impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(port: u16, database: &str) -> Program {
    Program(
        Command::new(env!("CARGO_BIN_EXE_ironstar"))
            .env("IRONSTAR_PORT", port.to_string())
            .env("IRONSTAR_DATABASE_URL", database)
            .env("IRONSTAR_ENABLE_ANALYTICS", "false")
            .env("IRONSTAR_ENABLE_ZENOH", "false")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("the program"),
    )
}

#[tokio::test]
async fn a_second_start_leaves_a_running_query_alone() {
    let folder = std::env::temp_dir().join(format!("ironstar-second-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("a folder");
    let database = format!("sqlite:{}?mode=rwc", folder.join("log.db").display());
    let port = TcpListener::bind("127.0.0.1:0")
        .and_then(|l| l.local_addr())
        .expect("a free port")
        .port();

    let _first = start(port, &database);
    let mut tries = 0;
    while TcpStream::connect(("127.0.0.1", port)).is_err() {
        tries += 1;
        assert!(tries < 100, "the first start does not listen");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    let pool = SqlitePoolOptions::new()
        .connect(&database)
        .await
        .expect("the log");
    let repo = Arc::new(SqliteEventRepository::new(pool));
    let query_id = QueryId::new();
    handle_query_session_command::<ZenohEventBus>(
        Arc::clone(&repo),
        None,
        QuerySessionCommand::StartQuery {
            query_id,
            sql: SqlQuery::new("select 1").expect("a query"),
            dataset_ref: None,
            chart_config: None,
            started_at: Utc::now(),
        },
    )
    .await
    .expect("a running query");

    let mut second = start(port, &database);
    let ended = tokio::task::spawn_blocking(move || second.0.wait())
        .await
        .expect("waiting")
        .expect("the second start");
    assert!(!ended.success(), "the port was taken");

    let session = query_session_state(&repo).await.expect("the session");
    assert_eq!(session.failed_count, 0, "{session:?}");
    let _ = std::fs::remove_dir_all(&folder);
}
