//! Two things at the same moment, on a file, as in a program that runs.

// Whether a request can move between threads is asked through all layers of the database.
#![recursion_limit = "256"]
#![expect(clippy::expect_used, reason = "tests")]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use ironstar_database::{Database, get};
use ironstar_door::{Account, Giver, People, PeopleError, Right, RightCommand, TABLES, UserId};
use ironstar_event_store::EVENTS_MIGRATION_SQL;
use ironstar_session::{Entry, SignedOut, Trusted};
use tokio::sync::Barrier;

const ISSUER: &str = "https://auth.example.org";
const ROUNDS: usize = 100;

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Folder {
    fn new(name: &str) -> Self {
        let folder = format!("ironstar-races-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(folder);
        std::fs::create_dir_all(&folder).expect("a folder");
        Self(folder)
    }

    async fn database(&self) -> Database {
        let database = Database::open(&self.0.join("log.db")).await;
        let database = database.expect("a database");
        let tables = [EVENTS_MIGRATION_SQL, TABLES[0], TABLES[1]];
        database.bring_up_to_date(&tables).await.expect("tables");
        database
    }
}

async fn people(name: &str) -> (Folder, Database, Arc<People>) {
    let folder = Folder::new(name);
    let database = folder.database().await;
    let people = Arc::new(People::new(&database, None));
    (folder, database, people)
}

/// Somebody with two accounts.
async fn somebody(people: &People, round: usize) -> (UserId, [Account; 2]) {
    let his = ["a", "b"].map(|which| Account::new(ISSUER, format!("{which}{round}")));
    let he = people.came(&his[0], None).await.expect("came");
    people.came(&his[1], Some(he)).await.expect("linked");
    (he, his)
}

async fn sessions_begun(database: &Database) -> i64 {
    let sql =
        "SELECT count(*) FROM events WHERE aggregate_type = 'Session' AND previous_id IS NULL";
    let rows = database.rows(sql, ()).await.expect("read");
    get(rows.first().expect("a row"), 0).expect("a number")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn of_two_accounts_that_are_taken_off_at_once_one_stays() {
    let (_folder, database, people) = people("accounts").await;
    let mut locked_out = 0;
    for round in 0..10 {
        let (he, his) = somebody(&people, round).await;
        // While somebody else writes, both get as far as they can without writing.
        let writing = database.write().await.expect("to write");
        let together = Arc::new(Barrier::new(3));
        let both = his.map(|account| {
            let (people, together) = (Arc::clone(&people), Arc::clone(&together));
            tokio::spawn(async move {
                together.wait().await;
                people.unlink(&account, he, Utc::now()).await
            })
        });
        together.wait().await;
        tokio::time::sleep(Duration::from_millis(50)).await;
        writing.undo().await;
        let mut refused = 0;
        for one in both {
            match one.await.expect("no panic") {
                Err(PeopleError::OnlyAccount) => refused += 1,
                other => other.expect("taken off"),
            }
        }
        let left = people.accounts_of(he).await.expect("read").len();
        assert_eq!(left, refused);
        locked_out += usize::from(left == 0);
    }
    assert_eq!(locked_out, 0, "of 10 people have no account left");
}

/// Each may give rights, and each takes that from the other. Had both done it, nobody could.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn of_two_who_take_the_right_from_each_other_one_keeps_it() {
    let folder = Folder::new("rights");
    let database = folder.database().await;
    let first = Account::new(ISSUER, "first");
    let settings = People::new(&database, Some(first.clone()));
    let he = settings.came(&first, None).await.expect("came");
    let giver = Giver::of(he, &settings.rights_of(he).await.expect("read")).expect("he may");
    // The settings name nobody any more.
    let people = Arc::new(People::new(&database, None));
    for round in 0..10 {
        let mut two = Vec::new();
        for which in ["a", "b"] {
            let account = Account::new(ISSUER, format!("{which}{round}"));
            let person = settings.came(&account, None).await.expect("came");
            let give = RightCommand::Give {
                person,
                right: Right::GiveRights,
                giver,
            };
            settings.change(&give).await.expect("given");
            let rights = people.rights_of(person).await.expect("read");
            two.push(Giver::of(person, &rights).expect("may"));
        }
        // While somebody else writes, both get as far as they can without writing.
        let writing = database.write().await.expect("to write");
        let together = Arc::new(Barrier::new(3));
        let both = [(two[0], two[1]), (two[1], two[0])].map(|(giver, other)| {
            let (people, together) = (Arc::clone(&people), Arc::clone(&together));
            tokio::spawn(async move {
                together.wait().await;
                let take = RightCommand::Take {
                    person: other.person(),
                    right: Right::GiveRights,
                    giver,
                };
                people.change(&take).await
            })
        });
        together.wait().await;
        tokio::time::sleep(Duration::from_millis(50)).await;
        writing.undo().await;
        let mut refused = 0;
        for one in both {
            match one.await.expect("no panic") {
                Err(PeopleError::NotAllowed) => refused += 1,
                other => other.expect("taken"),
            }
        }
        assert_eq!(refused, 1);
        let mut may = 0;
        for giver in two {
            let rights = people.rights_of(giver.person()).await.expect("read");
            may += usize::from(rights.contains(&Right::GiveRights));
        }
        assert_eq!(may, 1, "of two");
    }
}

/// His command was made while he had the right.
#[tokio::test]
async fn what_was_taken_from_somebody_he_does_not_give_back_to_himself() {
    let folder = Folder::new("himself");
    let database = folder.database().await;
    let [named, ada] = ["named", "ada"].map(|name| Account::new(ISSUER, name));
    let people = People::new(&database, Some(named.clone()));
    let named = people.came(&named, None).await.expect("came");
    let ada = people.came(&ada, None).await.expect("came");
    let giver = async |person| {
        let rights = people.rights_of(person).await.expect("read");
        Giver::of(person, &rights).expect("may")
    };
    let give = |person, giver| RightCommand::Give {
        person,
        right: Right::GiveRights,
        giver,
    };
    let first = giver(named).await;
    people.change(&give(ada, first)).await.expect("given");
    let before = giver(ada).await;
    let take = RightCommand::Take {
        person: ada,
        right: Right::GiveRights,
        giver: first,
    };
    people.change(&take).await.expect("taken");

    let back = people.change(&give(ada, before)).await;
    assert!(matches!(back, Err(PeopleError::NotAllowed)), "{back:?}");
    assert!(people.rights_of(ada).await.expect("read").is_empty());
    // Whom the settings name has the right without the log, and may write it down.
    people.change(&give(named, first)).await.expect("given");
}

/// Runs `ending` as soon as the log says that a session has begun, and counts the sessions that
/// are still open when both are done.
async fn outlive<F>(
    name: &str,
    ending: impl Fn(Arc<People>, Account, UserId, DateTime<Utc>) -> F,
) -> usize
where
    F: Future<Output = ()> + Send + 'static,
{
    let (_folder, database, people) = people(name).await;
    let mut open = 0;
    for round in 0..ROUNDS {
        let (he, [account, _]) = somebody(&people, round).await;
        let before = sessions_begun(&database).await;
        let begins = tokio::spawn({
            let (people, account) = (Arc::clone(&people), account.clone());
            async move {
                let there = Some(account.subject.clone());
                let session = people.begin_session(he, account, there, Utc::now());
                session.await.expect("a session")
            }
        });
        while sessions_begun(&database).await == before {
            tokio::task::yield_now().await;
        }
        let end = tokio::spawn(ending(Arc::clone(&people), account, he, Utc::now()));
        end.await.expect("ended");
        let token = begins.await.expect("begun");
        let entry = people.entry(Some(&token), Utc::now()).await.expect("read");
        open += usize::from(entry != Entry::SignIn);
    }
    open
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_session_that_has_begun_ends_with_its_account() {
    let open = outlive("unlink", |people, account, he, now| async move {
        people.unlink(&account, he, now).await.expect("taken off");
    });
    assert_eq!(open.await, 0, "of {ROUNDS} sessions outlive it");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_session_that_has_begun_ends_when_the_server_says_so() {
    let open = outlive("server", |people, account, _, now| async move {
        let trusted = Trusted {
            issuer: ISSUER.to_owned(),
            client: "example".to_owned(),
        };
        let said = SignedOut {
            issuer: ISSUER.to_owned(),
            audience: vec![trusted.client.clone()],
            session: Some(account.subject.clone()),
            subject: Some(account.subject),
            nonce: None,
            says_so: true,
        };
        let ended = people.signed_out_there(&said, &trusted, now);
        ended.await.expect("ended");
    });
    assert_eq!(open.await, 0, "of {ROUNDS} sessions outlive it");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_session_that_has_begun_ends_with_all() {
    let open = outlive("all", |people, _, _, now| async move {
        people.end_all(now).await.expect("ended");
    });
    assert_eq!(open.await, 0, "of {ROUNDS} sessions outlive it");
}

/// The callback asks whose the account is, and begins the session after it.
#[tokio::test]
async fn no_session_begins_by_an_account_that_was_taken_off_meanwhile() {
    let (_folder, database, people) = people("late").await;
    let (he, [account, _]) = somebody(&people, 0).await;
    assert_eq!(people.came(&account, None).await.expect("came"), he);
    people
        .unlink(&account, he, Utc::now())
        .await
        .expect("taken off");
    let late = people.begin_session(he, account, None, Utc::now()).await;
    assert!(matches!(late, Err(PeopleError::NotAllowed)), "{late:?}");
    assert_eq!(sessions_begun(&database).await, 0);
}
