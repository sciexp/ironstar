//! Checks that a log which was written once is still read the same.

#![expect(clippy::expect_used, reason = "tests")]

use chrono::{DateTime, TimeDelta, Utc};
use ironstar_database::Database;
use ironstar_door::{Known, People};
use ironstar_event_store::EVENTS_MIGRATION_SQL;
use ironstar_session::{Account, Entry, Right, UserId};
use ironstar_session_store::SESSIONS_MIGRATION_SQL;

const FIRST: &str = "247bab25-7833-4492-b2d1-7cf04c161e40";
const SECOND: &str = "51e0de4f-267d-4988-8aa7-89a831c70d3f";
const COOKIE: &str = "bnTim3dQfJqSopNuoJh3drZgpxXWJzY-F8hphaNrHRw";

fn person(number: &str) -> UserId {
    UserId::from_uuid(number.parse().expect("a number"))
}

#[tokio::test]
async fn a_kept_log_says_who_may_do_what() {
    let database = Database::in_memory().await.expect("a database");
    database
        .bring_up_to_date(&[EVENTS_MIGRATION_SQL, SESSIONS_MIGRATION_SQL])
        .await
        .expect("tables");
    let writing = database.write().await.expect("to write");
    writing
        .script(include_str!("kept_log.sql"))
        .await
        .expect("the rows");
    writing.commit().await.expect("kept");

    let account = |subject| Account::new("https://auth.example.org/", subject);
    let people = People::new(&database, Some(account("7f3a")));
    assert_eq!(
        people.everybody().await.expect("everybody"),
        [
            Known {
                person: person(FIRST),
                rights: vec![Right::Use, Right::GiveRights],
                named: true,
            },
            Known {
                person: person(SECOND),
                rights: vec![Right::Use],
                named: false,
            },
        ]
    );
    // Without the settings the first one has what the log says: nothing.
    let unnamed = People::new(&database, None);
    assert_eq!(unnamed.rights_of(person(FIRST)).await.expect("rights"), []);

    let begun: DateTime<Utc> = "2026-12-25T10:04:46Z".parse().expect("a time");
    let hour = |n| begun + TimeDelta::hours(n);
    assert_eq!(
        people.entry(Some(COOKIE), hour(11)).await.expect("entry"),
        Entry::In(person(SECOND), vec![Right::Use])
    );
    assert_eq!(
        people.entry(Some(COOKIE), hour(13)).await.expect("entry"),
        Entry::SignIn
    );
}
