//! A file that an earlier program left opens, keeps what is in it, and takes something new.

#![expect(clippy::expect_used, reason = "tests")]

use chrono::Utc;
use ironstar::application::todo::query_all_todos;
use ironstar::application::{give, runs};
use ironstar::infrastructure::MIGRATIONS;
use ironstar_database::{Database, get};
use ironstar_door::{Account, People};
use ironstar_event_bus::ZenohEventBus;
use ironstar_event_store::EventRepository;
use ironstar_run::MayBeUsed;
use ironstar_session::{LinkEvent, RightEvent, SessionEvent};
use ironstar_todo::{TodoCommand, TodoEvent, TodoId};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

/// What there is in the database, without what it keeps for itself.
async fn tables(database: &Database) -> Vec<(String, String)> {
    let sql = "SELECT name, sql FROM sqlite_schema
         WHERE sql IS NOT NULL AND name NOT LIKE '%turso%' AND name NOT LIKE 'sqlite%'
         ORDER BY name";
    let rows = database.rows(sql, ()).await.expect("the tables");
    let same = |sql: String| sql.replace("IF NOT EXISTS ", "");
    rows.iter()
        .map(|row| {
            let (name, sql) = (get(row, 0), get(row, 1));
            (name.expect("a name"), same(sql.expect("its text")))
        })
        .collect()
}

/// Reads an event by its type, and gives back what that type has understood.
fn understood(aggregate: &str, payload: &str) -> serde_json::Result<Value> {
    fn read<E: DeserializeOwned + Serialize>(payload: &str) -> serde_json::Result<Value> {
        serde_json::to_value(serde_json::from_str::<E>(payload)?)
    }
    match aggregate {
        "Account" => read::<LinkEvent>(payload),
        "Data" => read::<MayBeUsed>(payload),
        "Rights" => read::<RightEvent>(payload),
        "Ingestion" => read::<ironstar_run::IngestionEvent>(payload),
        "Run" => read::<runs::Event>(payload),
        "Session" => read::<SessionEvent>(payload),
        "Todo" => read::<TodoEvent>(payload),
        other => unreachable!("no type is named here for {other}"),
    }
}

async fn events(database: &Database) -> Vec<(i64, String, String)> {
    let sql = "SELECT id, event_id, payload FROM events ORDER BY id";
    let rows = database.rows(sql, ()).await.expect("the events");
    let all = rows.iter().map(|row| {
        let all = (get(row, 0), get(row, 1), get(row, 2));
        (
            all.0.expect("a place"),
            all.1.expect("a name"),
            all.2.expect("what it says"),
        )
    });
    all.collect()
}

#[tokio::test]
async fn a_file_with_four_scripts_gets_the_fifth_and_keeps_its_content() {
    let kept = Database::in_memory().await.expect("a database");
    let writing = kept.write().await.expect("to write");
    let script = writing.script(include_str!("kept_file.sql")).await;
    script.expect("the file");
    let version = writing.script("PRAGMA user_version = 4").await;
    version.expect("as many as it has seen");
    writing.commit().await.expect("kept");
    let before = events(&kept).await;
    assert_eq!(before.len(), 15);

    for _ in ["the first start", "the next one"] {
        kept.bring_up_to_date(&MIGRATIONS).await.expect("tables");
        assert_eq!(events(&kept).await, before);
    }
    let sql = "SELECT aggregate_type, payload FROM events";
    for row in kept.rows(sql, ()).await.expect("the events") {
        let (aggregate, payload): (String, String) = (
            get(&row, 0).expect("a kind"),
            get(&row, 1).expect("what it says"),
        );
        let said: Value = serde_json::from_str(&payload).expect("JSON");
        let read = understood(&aggregate, &payload);
        assert_eq!(read.expect("still understood"), said, "{aggregate}");
    }
    let new = Database::in_memory().await.expect("a database");
    new.bring_up_to_date(&MIGRATIONS).await.expect("tables");
    assert_eq!(tables(&kept).await, tables(&new).await);

    let list = EventRepository::<TodoCommand, TodoEvent>::new(kept.clone());
    let create = TodoCommand::Create {
        id: TodoId::new(),
        text: "new: a third entry".to_owned(),
        created_at: Utc::now(),
    };
    let nobody: Option<&ZenohEventBus> = None;
    give(&list, nobody, create).await.expect("written");
    let shown = query_all_todos(&list).await.expect("the list");
    let shown = shown.todos.iter().map(|t| (t.text.as_str(), t.completed));
    assert_eq!(
        shown.collect::<Vec<_>>(),
        [
            ("kept: a first entry", false),
            ("kept: a done entry", true),
            ("new: a third entry", false),
        ]
    );
    let bob = Account::new("https://auth.example.org/", "bob");
    let people = People::new(&kept, None);
    let owner = people.owner(&bob).await.expect("read");
    assert_eq!(
        people.came(&bob, None).await.expect("came"),
        owner.expect("him")
    );
}
