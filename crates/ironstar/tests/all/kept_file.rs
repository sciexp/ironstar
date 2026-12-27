//! A file that an earlier program left opens, keeps what is in it, and takes something new.

#![expect(clippy::expect_used, reason = "tests")]

use chrono::Utc;
use ironstar::application::give;
use ironstar::application::todo::query_all_todos;
use ironstar::infrastructure::MIGRATIONS;
use ironstar::infrastructure::event_bus::ZenohEventBus;
use ironstar::infrastructure::event_store::EventRepository;
use ironstar_database::{Database, get};
use ironstar_door::{Account, People};
use ironstar_todo::{TodoCommand, TodoEvent, TodoId};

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
