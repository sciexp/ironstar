//! The sign-in server has lost its data, and calls somebody otherwise.

#![expect(clippy::expect_used, reason = "tests")]

use chrono::Utc;
use ironstar_database::Database;
use ironstar_door::{Account, Giver, People, PeopleError, Right, RightCommand, TABLES};
use ironstar_event_store::EVENTS_MIGRATION_SQL;

fn account(name: &str) -> Account {
    Account::new("https://auth.example.org", name)
}

async fn database() -> Database {
    let database = Database::in_memory().await.expect("a database");
    database
        .bring_up_to_date(&[EVENTS_MIGRATION_SQL, TABLES[0], TABLES[1]])
        .await
        .expect("tables");
    database
}

#[tokio::test]
async fn he_comes_in_by_the_new_name_and_nobody_by_the_old() {
    let people = People::new(&database().await, None);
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
    let (old, new) = (account("old"), account("new"));
    let people = People::new(&database().await, Some(old.clone()));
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

/// After such a loss it is that very account that has another name.
#[tokio::test]
async fn the_account_that_the_settings_name_can_be_renamed_before_them_or_after() {
    let (old, new) = (account("old"), account("new"));
    for settings_first in [true, false] {
        let database = database().await;
        let [before, after] = [&old, &new].map(|a| People::new(&database, Some(a.clone())));
        let all = before
            .rights_of(before.came(&old, None).await.expect("came"))
            .await;
        let all = all.expect("read");
        assert!(all.contains(&Right::GiveRights));
        let he = before.came(&old, None).await.expect("came");
        if settings_first {
            // He has signed in, and was a stranger with every right.
            let stranger = after.came(&new, None).await.expect("came");
            assert_eq!(after.rights_of(stranger).await.expect("read"), all);
            let done = after.renamed(&old, &new, Utc::now()).await;
            assert_eq!(done.expect("renamed"), he);
        } else {
            let done = before.renamed(&old, &new, Utc::now()).await;
            assert_eq!(done.expect("renamed"), he);
            assert_eq!(before.came(&new, None).await.expect("came"), he);
            assert_eq!(before.rights_of(he).await.expect("read"), []);
        }
        assert_eq!(after.came(&new, None).await.expect("came"), he);
        assert_eq!(after.rights_of(he).await.expect("read"), all);
    }
}
