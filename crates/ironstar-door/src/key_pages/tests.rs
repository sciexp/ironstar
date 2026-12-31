//! A right that only his own tick gives.

use std::sync::Arc;

use crate::{
    Account, Door, Entrance, KeyNeeds, KeyRight, List, Name, NewKey, People, Principal, Scope,
    SignInServer, TABLES, Tick, UserId, Way, principal_routes,
};
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::request::Builder;
use axum::http::{Request, StatusCode};
use chrono::{TimeDelta, Utc};
use hypertext::prelude::*;
use ironstar_database::Database;
use ironstar_event_store::EVENTS_MIGRATION_SQL;
use ironstar_session::Trusted;
use tower::ServiceExt;

const NAME: Name = Name::new("example");
const RIGHTS: [KeyRight; 3] = [
    KeyRight {
        name: "read",
        says: "It reads the notes.",
        short: "read the notes",
        tick: Tick::Set,
    },
    KeyRight {
        name: "write",
        says: "It writes notes.",
        short: "write notes",
        tick: Tick::Unset,
    },
    KeyRight {
        name: "diary",
        says: "It reads the diary.",
        short: "read the diary",
        tick: Tick::OwnOnly,
    },
];

struct There {
    app: Router,
    people: People,
    person: UserId,
    session: String,
}

async fn there() -> There {
    let database = Database::in_memory().await.expect("a database");
    let tables = [EVENTS_MIGRATION_SQL, TABLES[0], TABLES[1]];
    database.bring_up_to_date(&tables).await.expect("tables");
    let account = Account::new("https://auth.example.org", "one");
    let people = People::new(&database, Some(account.clone()));
    let person = people.came(&account, None).await.expect("came");
    let session = people.begin_session(person, account.clone(), None, Utc::now());
    let session = session.await.expect("a session");
    let trusted = Trusted {
        issuer: "https://auth.example.org".to_owned(),
        client: "example".to_owned(),
    };
    let door = Door {
        people: People::new(&database, Some(account.clone())),
        server: SignInServer::new(trusted, String::new()).expect("a client"),
        address: "http://localhost:3000".to_owned(),
        name: NAME,
        look: Box::new(|_, content| content.render()),
        rights: &RIGHTS,
    };
    let entrance = Entrance::SignIn(Arc::new(door));
    let known = async |principal: Principal| {
        let known = principal.has_key_for("diary").await.expect("read");
        format!("{known:?}")
    };
    let has = async |principal: Principal| {
        let scope = &principal.key().expect("a key").scope;
        format!("{:?}", RIGHTS.map(|right| scope.has(right.name)))
    };
    let app = List::default()
        .page("/known", known)
        .read("/has", KeyNeeds::AskedByTheRules, has)
        .read("/diary", KeyNeeds::Right("diary"), async || "Dear diary")
        .router(&entrance)
        .merge(principal_routes(&entrance));
    There {
        app,
        people,
        person,
        session,
    }
}

impl There {
    async fn key(&self, scope: Scope, ends: Option<TimeDelta>) -> String {
        let way = Way::Page {
            proved: Some("a key".to_owned()),
        };
        let new = NewKey {
            name: "a run".to_owned(),
            scope,
            alone: false,
            ends: ends.map(|ends| Utc::now() + ends),
        };
        // It was made an hour ago.
        let made = Utc::now() - TimeDelta::hours(1);
        let made = self
            .people
            .make_key(NAME, self.person, &way, "a key", new, made);
        format!("Bearer {}", made.await.expect("a key").once())
    }

    async fn asks(&self, request: Builder, body: &str) -> (StatusCode, String) {
        let request = request
            .body(Body::from(body.to_owned()))
            .expect("a request");
        let answer = self.app.clone().oneshot(request).await.expect("an answer");
        let status = answer.status();
        let body = to_bytes(answer.into_body(), 100_000).await.expect("a body");
        let body = String::from_utf8(body.to_vec()).expect("a text");
        (status, body)
    }

    async fn page(&self, path: &str) -> String {
        let cookie = format!("example-session={}", self.session);
        let (status, body) = self
            .asks(Request::get(path).header("cookie", cookie), "")
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body
    }

    async fn by(&self, key: &str, path: &str) -> (StatusCode, String) {
        let request = Request::get(path).header("authorization", key);
        self.asks(request, "").await
    }
}

#[tokio::test]
async fn everything_does_not_contain_what_takes_its_own_tick() {
    let there = there().await;
    let all = there.key(Scope::All, None).await;
    assert_eq!(there.by(&all, "/diary").await.0, StatusCode::FORBIDDEN);
    assert_eq!(there.by(&all, "/has").await.1, "[true, true, false]");
    let own = there.key(Scope::Only(vec!["diary".to_owned()]), None).await;
    let (status, says) = there.by(&own, "/diary").await;
    assert_eq!((status, says.as_str()), (StatusCode::OK, "Dear diary"));
    assert_eq!(there.by(&own, "/has").await.1, "[false, false, true]");
}

#[tokio::test]
async fn the_page_says_what_everything_leaves_out_and_makes_no_key_of_both_kinds() {
    let there = there().await;
    there.key(Scope::All, None).await;
    let page = there.page("/keys").await;
    assert!(
        page.contains(
            "Everything that you may, also what is added later, but not to read the diary."
        ),
        "{page}"
    );
    assert!(
        page.contains("all of the above, also to write notes, but not to read the diary, and what"),
        "{page}"
    );
    let post = || {
        Request::post("/keys")
            .header("cookie", format!("example-session={}", there.session))
            .header("content-type", "application/x-www-form-urlencoded")
    };
    let both = "name=a&may%3A*=yes&may%3Adiary=yes&days=90";
    let (status, says) = there.asks(post(), both).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{says}");
    assert!(says.contains("tick each right by itself"), "{says}");
}

#[tokio::test]
async fn a_program_can_ask_whether_a_key_that_opens_has_a_right() {
    let there = there().await;
    assert_eq!(there.page("/known").await, "Some(false)");
    there.key(Scope::All, None).await;
    let own = || Scope::Only(vec!["diary".to_owned()]);
    // Its time is over.
    there.key(own(), Some(-TimeDelta::minutes(1))).await;
    assert_eq!(there.page("/known").await, "Some(false)");
    there.key(own(), None).await;
    assert_eq!(there.page("/known").await, "Some(true)");
    assert_eq!(
        Principal::local().has_key_for("diary").await.expect("read"),
        None
    );
}
