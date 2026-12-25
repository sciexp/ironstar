//! The sign-in server has lost its data, and calls somebody otherwise.

#![expect(clippy::expect_used, reason = "tests")]

use chrono::Utc;
use ironstar_database::Database;
use ironstar_door::{Account, Giver, People, PeopleError, Right, RightCommand, TABLES};
use ironstar_event_store::EVENTS_MIGRATION_SQL;

fn account(name: &str) -> Account {
    Account::new("https://auth.example.org", name)
}

async fn people() -> People {
    let database = Database::in_memory().await.expect("a database");
    database
        .bring_up_to_date(&[EVENTS_MIGRATION_SQL, TABLES[0], TABLES[1]])
        .await
        .expect("tables");
    People::new(&database, None)
}

#[tokio::test]
async fn he_comes_in_by_the_new_name_and_nobody_by_the_old() {
    let people = people().await;
    let (old, new) = (account("old"), account("new"));
    let nobody = people.renamed(&old, &new, Utc::now()).await;
    assert!(matches!(nobody, Err(PeopleError::Nobody)));
    let he = people.came(&old, None).await.expect("came");
    let was = people.begin_session(he, old.clone(), None, Utc::now());
    was.await.expect("a session");
    // He has tried already, and was a stranger.
    let stranger = people.came(&new, None).await.expect("came");
    let session = people.begin_session(stranger, new.clone(), None, Utc::now());
    let session = session.await.expect("a session");
    assert_ne!(he, stranger);
    for _ in ["once", "after an interruption"] {
        let now = people.came(&old, Some(he)).await;
        assert_eq!(now.expect("still or again his"), he);
        let done = people.renamed(&old, &new, Utc::now()).await;
        assert_eq!(done.expect("renamed"), he);
        assert_eq!(
            people.accounts_of(he).await.expect("read"),
            std::slice::from_ref(&new)
        );
        assert_eq!(people.came(&new, None).await.expect("came"), he);
    }
    assert!(
        people.end_session(&session, Utc::now()).await.is_ok(),
        "ended already"
    );
    // Whoever the server calls so from now on is somebody else.
    assert_ne!(people.came(&old, None).await.expect("came"), he);
}

#[tokio::test]
async fn nobody_loses_an_account_who_has_something() {
    let people = people().await;
    let (old, new) = (account("old"), account("new"));
    let he = people.came(&old, None).await.expect("came");
    let other = people.came(&new, None).await.expect("came");
    let giver = Giver::of(he, &[Right::GiveRights]).expect("he may");
    let give = RightCommand::Give {
        person: other,
        right: Right::Use,
        giver,
    };
    people.change(&give).await.expect("given");
    let refused = people.renamed(&old, &new, Utc::now()).await;
    assert!(matches!(refused, Err(PeopleError::Link(_))));
    for (person, his) in [(he, &old), (other, &new)] {
        assert_eq!(
            people.accounts_of(person).await.expect("read"),
            std::slice::from_ref(his)
        );
    }
}
