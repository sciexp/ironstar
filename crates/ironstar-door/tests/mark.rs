//! What tells one sign-in from another.

// Whether a request can move between threads is asked through all layers of the database.
#![recursion_limit = "256"]
#![expect(clippy::expect_used, reason = "tests")]

use std::sync::Arc;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::Request;
use chrono::Utc;
use hypertext::prelude::*;
use ironstar_database::Database;
use ironstar_door::{
    Account, Door, Entrance, KeyNeeds, KeyRight, List, Name, NewKey, People, Principal, Scope,
    SignInServer, TABLES, Tick, Way,
};
use ironstar_event_store::EVENTS_MIGRATION_SQL;
use ironstar_session::Trusted;
use sha2::{Digest, Sha256};
use tower::ServiceExt;

const NAME: Name = Name::new("example");
const READ: KeyRight = KeyRight {
    name: "read",
    says: "It reads.",
    short: "read",
    tick: Tick::Set,
};

async fn mark(app: &Router, header: &str, value: String) -> String {
    let request = Request::get("/mark").header(header, value);
    let request = request.body(Body::empty()).expect("a request");
    let answer = app.clone().oneshot(request).await.expect("an answer");
    assert_eq!(answer.status(), 200);
    let body = to_bytes(answer.into_body(), 1000).await.expect("a body");
    String::from_utf8(body.to_vec()).expect("a text")
}

#[tokio::test]
async fn each_sign_in_and_each_key_has_a_mark_of_its_own_that_opens_nothing() {
    let database = Database::in_memory().await.expect("a database");
    let tables = [EVENTS_MIGRATION_SQL, TABLES[0], TABLES[1]];
    database.bring_up_to_date(&tables).await.expect("tables");
    let account = Account::new("https://auth.example.org", "one");
    let people = People::new(&database, Some(account.clone()));
    let person = people.came(&account, None).await.expect("came");

    let mut texts = Vec::new();
    for _ in 0..2 {
        let session = people.begin_session(person, account.clone(), None, Utc::now());
        texts.push(session.await.expect("a session"));
    }
    let way = Way::Page {
        proved: Some("a key".to_owned()),
    };
    let new = NewKey {
        name: "a run".to_owned(),
        scope: Scope::Only(vec![READ.name.to_owned()]),
        alone: false,
        ends: None,
    };
    let key = people.make_key(NAME, person, &way, "a key", new, Utc::now());
    let key = key.await.expect("a key");

    let trusted = Trusted {
        issuer: "https://auth.example.org".to_owned(),
        client: "example".to_owned(),
    };
    let door = Door {
        people,
        server: SignInServer::new(trusted, String::new()).expect("a client"),
        address: "http://localhost:3000".to_owned(),
        name: NAME,
        look: Box::new(|_, content| content.render()),
        rights: &[READ],
    };
    let app = List::default()
        .read(
            "/mark",
            KeyNeeds::Right(READ.name),
            async |principal: Principal| principal.mark(),
        )
        .router(&Entrance::SignIn(Arc::new(door)));

    let cookie = |text: &str| format!("example-session={text}");
    let first = mark(&app, "cookie", cookie(&texts[0])).await;
    let second = mark(&app, "cookie", cookie(&texts[1])).await;
    let by_key = mark(&app, "authorization", format!("Bearer {}", key.once())).await;
    assert_ne!(first, second, "two sign-ins of one person");
    assert!(by_key != first && by_key != second, "his key");
    assert_eq!(mark(&app, "cookie", cookie(&texts[0])).await, first);

    // Neither what he shows nor what the door finds him by, however that is written.
    assert!(first != texts[0] && by_key != key.once());
    let hash = Sha256::digest(&texts[0]);
    let found_by: String = hash.iter().map(|byte| format!("{byte:02x}")).collect();
    assert_ne!(first, found_by, "the hash of his cookie");
    assert_ne!(by_key, key.hash().0, "the hash of his key");
}
