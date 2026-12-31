//! Signing in, with a sign-in server that is made up, over real connections.

#![allow(clippy::expect_used, clippy::indexing_slicing)]

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use crate::support::{CLIENT, Lie, SECRET, Server};
use axum::middleware::from_fn_with_state;
use chrono::Utc;
use hypertext::prelude::*;
use ironstar::infrastructure::AssetManifest;
use ironstar::presentation::app_router;
use ironstar::presentation::layout::look;
use ironstar::state::AppState;
use ironstar_core::{EventType, Identifier, IsFinal};
use ironstar_database::Database;
use ironstar_door::{
    Door, Entrance, KeyNeeds, KeyRight, KeyText, List, Local, Name, People, Principal,
    SignInServer, Tick, Verb, own_pages_only,
};
use ironstar_event_bus::{ZenohEventBus, open_embedded_session};
use ironstar_event_store::{EVENTS_MIGRATION_SQL, EventRepository, GiveError};
use ironstar_session::{Account, Trusted, UserId};
use ironstar_session_store::{KEYS_MIGRATION_SQL, SESSIONS_MIGRATION_SQL};
use ironstar_workspace::workspace::{Visibility, WorkspaceId};
use ironstar_workspace::{WorkspaceCommand, WorkspaceEvent, workspace_decider};
use reqwest::{Method, RequestBuilder, StatusCode};
use serde_json::{Value, json};

/// The settings name this subject.
const FIRST: &str = "7f3a";

struct Ironstar {
    database: Database,
    address: String,
    server: Arc<Server>,
}

async fn ironstar() -> Ironstar {
    let server = Server::start().await;
    let database = Database::in_memory().await.expect("a database");
    database
        .bring_up_to_date(&[EVENTS_MIGRATION_SQL, SESSIONS_MIGRATION_SQL])
        .await
        .expect("tables");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("a port");
    let address = format!("http://{}", listener.local_addr().expect("its number"));
    let trusted = Trusted {
        issuer: server.issuer.clone(),
        client: CLIENT.into(),
    };
    let door = Door {
        people: People::new(&database, Some(Account::new(&server.issuer, FIRST))),
        server: SignInServer::new(trusted, SECRET.into()).expect("a client"),
        address: address.clone(),
        name: Name::new("ironstar"),
        look: look(AssetManifest::default()),
        rights: &[],
    };
    let bus = open_embedded_session().await.expect("a bus");
    let state = AppState::new(database.clone(), AssetManifest::default())
        .with_event_bus(Arc::new(ZenohEventBus::new(Arc::new(bus))));
    let app = app_router(state, &Entrance::SignIn(Arc::new(door)))
        .layer(from_fn_with_state(None::<Arc<str>>, own_pages_only));
    tokio::spawn(async move { axum::serve(listener, app).await });
    Ironstar {
        database,
        address,
        server,
    }
}

struct Answer {
    status: StatusCode,
    place: Option<String>,
    cookies: Vec<String>,
    body: String,
}

/// Keeps cookies, and goes where it is sent only when told.
struct Browser {
    http: reqwest::Client,
    address: String,
    cookies: BTreeMap<String, String>,
}

impl Browser {
    fn new(ironstar: &Ironstar) -> Self {
        Self {
            http: reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .expect("a browser"),
            address: ironstar.address.clone(),
            cookies: BTreeMap::new(),
        }
    }

    fn request(&self, method: Method, place: &str) -> RequestBuilder {
        let place = if place.starts_with('/') {
            format!("{}{place}", self.address)
        } else {
            place.to_owned()
        };
        self.http.request(method, place)
    }

    async fn send(&mut self, request: RequestBuilder) -> Answer {
        let cookies: Vec<_> = self
            .cookies
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect();
        let answer = request
            .header("cookie", cookies.join("; "))
            .send()
            .await
            .expect("an answer");
        let header = |name| {
            answer
                .headers()
                .get_all(name)
                .iter()
                .map(|v| v.to_str().expect("text").to_owned())
                .collect::<Vec<_>>()
        };
        let cookies = header("set-cookie");
        for cookie in &cookies {
            let (name, value) = cookie
                .split(';')
                .next()
                .and_then(|pair| pair.split_once('='))
                .expect("a cookie");
            if value.is_empty() {
                self.cookies.remove(name);
            } else {
                self.cookies.insert(name.into(), value.into());
            }
        }
        Answer {
            status: answer.status(),
            place: header("location").pop(),
            cookies,
            body: answer.text().await.expect("a body"),
        }
    }

    async fn see(&mut self, page: &str) -> Answer {
        let request = self
            .request(Method::GET, page)
            .header("accept", "text/html");
        self.send(request).await
    }

    async fn post(&mut self, page: &str, form: &[(&str, &str)]) -> Answer {
        let request = self.request(Method::POST, page).form(form);
        self.send(request).await
    }

    /// Presses a button that leads to the sign-in server, and stops before the way back is
    /// used. Gives the address of the way back.
    async fn by_way_of_server(&mut self, page: &str, form: &[(&str, &str)]) -> String {
        let answer = self.post(page, form).await;
        assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
        let there = answer.place.expect("a place");
        self.see(&there).await.place.expect("the way back")
    }

    async fn sign_in(&mut self) -> Answer {
        let back = self
            .by_way_of_server("/sign-in", &[("back", "/todos")])
            .await;
        self.see(&back).await
    }

    async fn is_in(&mut self) -> bool {
        self.see("/todos/api").await.status == StatusCode::OK
    }

    /// His number, as his own page tells it.
    async fn number(&mut self) -> String {
        let page = self.see("/you").await.body;
        let (_, rest) = page.split_once("<code>").expect("a number");
        rest.split_once("</code>").expect("its end").0.to_owned()
    }
}

async fn first(ironstar: &Ironstar) -> Browser {
    ironstar.server.say(|says| {
        says.subject = FIRST;
        says.session = "first";
    });
    let mut browser = Browser::new(ironstar);
    assert_eq!(
        browser.sign_in().await.place.as_deref(),
        Some("/todos"),
        "the one in the settings comes in"
    );
    browser
}

#[tokio::test(flavor = "multi_thread")]
async fn no_answer_may_be_shown_in_a_frame() {
    let ironstar = ironstar().await;
    let browser = Browser::new(&ironstar);
    for (method, place, status) in [
        (Method::GET, "/sign-in", StatusCode::OK),
        (Method::GET, "/health/ready", StatusCode::OK),
        (Method::GET, "/static/nothing.css", StatusCode::NOT_FOUND),
        (Method::POST, "/sign-out", StatusCode::FORBIDDEN),
    ] {
        let asked = browser
            .request(method, place)
            .header("origin", "https://neighbor.example.org");
        let answer = asked.send().await.expect("an answer");
        assert_eq!(answer.status(), status, "{place}");
        let policy = answer.headers().get("content-security-policy");
        assert_eq!(
            policy.map(|p| p.as_bytes()),
            Some(b"frame-ancestors 'none'".as_slice()),
            "{place}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_shown_before_somebody_signs_in() {
    let ironstar = ironstar().await;
    let mut browser = Browser::new(&ironstar);

    let page = browser.see("/charts/days?x=1").await;
    assert_eq!(
        page.place.as_deref(),
        Some("/sign-in?back=%2Fcharts%2Fdays%3Fx%3D1")
    );
    for place in [
        "/todos/api",
        "/todos/api/feed",
        "/analytics/api/queries",
        "/analytics/api/feed",
        "/charts/api/days/1/data",
        "/data",
        "/runs",
        "/runs/api/feed",
        "/workspace/api",
        "/people",
    ] {
        let request = browser.request(Method::GET, place);
        let answer = browser.send(request).await;
        assert_eq!(answer.status, StatusCode::UNAUTHORIZED, "{place}");
        assert_eq!(answer.body, "", "{place}");
    }
    let request = browser
        .request(Method::POST, "/todos/api")
        .json(&json!({ "text": "x" }));
    assert_eq!(browser.send(request).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(browser.see("/health/ready").await.status, StatusCode::OK);
}

#[tokio::test(flavor = "multi_thread")]
async fn he_comes_in_and_goes_out() {
    let ironstar = ironstar().await;
    let mut browser = Browser::new(&ironstar);
    ironstar.server.say(|says| says.subject = FIRST);
    let answer = browser.sign_in().await;
    assert_eq!(answer.place.as_deref(), Some("/todos"));
    let session = answer
        .cookies
        .iter()
        .find(|c| c.starts_with("ironstar-session="))
        .expect("a session");
    for word in ["HttpOnly", "SameSite=Lax", "Path=/", "Max-Age=43200"] {
        assert!(session.contains(word), "{word}: {session}");
    }
    assert!(browser.is_in().await);

    let before = browser.cookies.clone();
    let answer = browser.post("/sign-out", &[]).await;
    assert_eq!(
        answer.place,
        Some(format!("{}logout", ironstar.server.issuer))
    );
    assert!(!browser.is_in().await);
    // Also for somebody who has kept the cookie.
    browser.cookies = before;
    assert!(!browser.is_in().await);
}

#[tokio::test(flavor = "multi_thread")]
async fn no_lie_lets_anybody_in() {
    let ironstar = ironstar().await;
    for lie in [
        Lie::OtherKey,
        Lie::PublicKeyAsSecret,
        Lie::Unsigned,
        Lie::OtherIssuer,
        Lie::OtherAudience,
        Lie::MoreAudience,
        Lie::OtherNonce,
        Lie::NoNonce,
        Lie::Expired,
        Lie::NoSubject,
        Lie::UnknownExtension,
        Lie::None,
    ] {
        ironstar.server.say(|says| {
            says.subject = FIRST;
            says.lie = lie;
        });
        let mut browser = Browser::new(&ironstar);
        browser.sign_in().await;
        assert_eq!(browser.is_in().await, lie == Lie::None, "{lie:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_is_good_once_and_in_one_browser() {
    let ironstar = ironstar().await;
    ironstar.server.say(|says| says.subject = FIRST);
    let mut his = Browser::new(&ironstar);
    let back = his.by_way_of_server("/sign-in", &[]).await;

    // Somebody else is made to follow the link, and would then be signed in as him.
    let mut other = Browser::new(&ironstar);
    assert_eq!(other.see(&back).await.status, StatusCode::BAD_REQUEST);
    assert!(!other.is_in().await);
    // And that has used it up.
    assert_eq!(his.see(&back).await.status, StatusCode::BAD_REQUEST);
    assert!(!his.is_in().await);

    let back = his.by_way_of_server("/sign-in", &[]).await;
    his.see(&back).await;
    assert!(his.is_in().await);
    assert_eq!(his.see(&back).await.status, StatusCode::BAD_REQUEST);

    let back = his
        .by_way_of_server("/sign-in", &[("back", "//evil.example")])
        .await;
    assert_eq!(his.see(&back).await.place.as_deref(), Some("/"));
}

#[tokio::test(flavor = "multi_thread")]
async fn rights_are_given_and_taken() {
    let ironstar = ironstar().await;
    let mut first = first(&ironstar).await;
    let mut bob = Browser::new(&ironstar);
    ironstar.server.say(|says| {
        says.subject = "bob";
        says.session = "bob";
    });
    bob.sign_in().await;
    assert!(!bob.is_in().await);
    let page = bob.see("/todos").await;
    assert_eq!(page.status, StatusCode::FORBIDDEN);
    let number = bob.number().await;
    assert!(page.body.contains(&number));

    let give = format!("give use {number}");
    let more = format!("give give-rights {number}");
    // He cannot give himself anything, and not begin it either.
    for wish in [&give, &more] {
        let answer = bob.post("/people", &[("wish", wish)]).await;
        assert_eq!(answer.status, StatusCode::UNAUTHORIZED);
    }

    // The first one has to prove that it is he. Bob is still at the server.
    let back = first.by_way_of_server("/people", &[("wish", &give)]).await;
    assert_eq!(first.see(&back).await.status, StatusCode::FORBIDDEN);
    assert!(!bob.is_in().await);
    ironstar.server.say(|says| says.subject = FIRST);
    for (passkey, ago) in [(false, 0), (true, 100)] {
        ironstar.server.say(|says| {
            says.passkey = passkey;
            says.ago = ago;
        });
        let back = first.by_way_of_server("/people", &[("wish", &give)]).await;
        assert_eq!(first.see(&back).await.status, StatusCode::FORBIDDEN);
        assert!(!bob.is_in().await, "passkey {passkey}, {ago} s ago");
    }
    ironstar.server.say(|says| {
        says.passkey = true;
        says.ago = 0;
    });
    let back = first.by_way_of_server("/people", &[("wish", &give)]).await;
    assert_eq!(first.see(&back).await.place.as_deref(), Some("/people"));
    assert!(bob.is_in().await);
    // Now he may use it, but still not give rights.
    assert_eq!(bob.see("/people").await.status, StatusCode::FORBIDDEN);
    let answer = bob.post("/people", &[("wish", &more)]).await;
    assert_eq!(answer.status, StatusCode::FORBIDDEN);

    let take = format!("take use {number}");
    let back = first.by_way_of_server("/people", &[("wish", &take)]).await;
    first.see(&back).await;
    assert!(!bob.is_in().await, "gone with the next request");
}

/// Asks for another account, and proves first that it is he.
async fn link(ironstar: &Ironstar, browser: &mut Browser, other: &'static str) -> Answer {
    let back = browser.by_way_of_server("/you", &[("wish", "link")]).await;
    let there = browser.see(&back).await.place.expect("the server again");
    assert!(there.starts_with(&ironstar.server.issuer), "{there}");
    assert!(there.contains("prompt=login"), "{there}");
    ironstar.server.say(|says| says.subject = other);
    let back = browser.see(&there).await.place.expect("the way back");
    browser.see(&back).await
}

#[tokio::test(flavor = "multi_thread")]
async fn another_account_is_linked_only_on_purpose() {
    let ironstar = ironstar().await;
    let mut first = first(&ironstar).await;
    let number = first.number().await;
    let answer = link(&ironstar, &mut first, "other").await;
    assert_eq!(answer.place.as_deref(), Some("/you"));
    let mut elsewhere = Browser::new(&ironstar);
    elsewhere.sign_in().await;
    assert_eq!(elsewhere.number().await, number);
    assert!(elsewhere.is_in().await);
    ironstar.server.say(|says| says.subject = FIRST);
    let answer = link(&ironstar, &mut first, "other").await;
    assert_eq!(answer.status, StatusCode::CONFLICT, "his already");

    // At the same computer somebody else signs in: he is himself, and nothing is linked.
    ironstar.server.say(|says| says.subject = "bob");
    let mut same = Browser::new(&ironstar);
    same.cookies = first.cookies.clone();
    same.sign_in().await;
    let bobs = same.number().await;
    assert_ne!(bobs, number);
    // And his account is not taken from him.
    ironstar.server.say(|says| says.subject = "other");
    let answer = link(&ironstar, &mut elsewhere, "bob").await;
    assert_eq!(answer.status, StatusCode::CONFLICT);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_minute_at_an_open_session_does_not_make_him_somebody_else_for_ever() {
    let ironstar = ironstar().await;
    let mut hers = first(&ironstar).await;
    let number = hers.number().await;

    // Bob sits at her computer. He cannot prove that he is she.
    ironstar.server.say(|says| says.subject = "bob");
    let back = hers.by_way_of_server("/you", &[("wish", "link")]).await;
    assert_eq!(hers.see(&back).await.status, StatusCode::FORBIDDEN);
    let mut his = Browser::new(&ironstar);
    his.sign_in().await;
    assert_ne!(his.number().await, number);

    // She has proved it, goes away, and signs out elsewhere in the meantime.
    ironstar.server.say(|says| says.subject = FIRST);
    let back = hers.by_way_of_server("/you", &[("wish", "link")]).await;
    let there = hers.see(&back).await.place.expect("the server again");
    let mut other_tab = Browser::new(&ironstar);
    other_tab.cookies = hers.cookies.clone();
    other_tab.post("/sign-out", &[]).await;
    ironstar.server.say(|says| says.subject = "new");
    let back = hers.see(&there).await.place.expect("the way back");
    assert_eq!(hers.see(&back).await.status, StatusCode::BAD_REQUEST);
    let mut new = Browser::new(&ironstar);
    new.sign_in().await;
    assert_ne!(new.number().await, number);
}

#[tokio::test(flavor = "multi_thread")]
async fn after_an_older_copy_everybody_signs_in_again() {
    let ironstar = ironstar().await;
    let mut first = first(&ironstar).await;
    assert!(first.is_in().await);
    let people = People::new(&ironstar.database, None);
    assert_eq!(people.end_all(Utc::now()).await.expect("ended"), 1);
    assert!(!first.is_in().await);
    assert_eq!(people.end_all(Utc::now()).await.expect("again"), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn who_has_no_right_sees_what_the_settings_want() {
    let ironstar = ironstar().await;
    ironstar.server.say(|says| says.subject = "newcomer");
    let mut browser = Browser::new(&ironstar);
    browser.sign_in().await;
    let page = browser.see("/you").await.body;
    assert!(page.contains("<code>newcomer</code>"), "{page}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_account_is_taken_off_with_its_sessions_and_never_the_last() {
    let ironstar = ironstar().await;
    let mut first = first(&ironstar).await;
    let unlink = |subject| format!("unlink {} {subject}", ironstar.server.issuer);
    let only = unlink(FIRST);
    let back = first.by_way_of_server("/you", &[("wish", &only)]).await;
    assert_eq!(first.see(&back).await.status, StatusCode::CONFLICT);
    assert!(first.is_in().await);

    link(&ironstar, &mut first, "other").await;
    let mut elsewhere = Browser::new(&ironstar);
    elsewhere.sign_in().await;
    assert!(elsewhere.is_in().await);
    ironstar.server.say(|says| says.subject = FIRST);
    let other = unlink("other");
    let back = first.by_way_of_server("/you", &[("wish", &other)]).await;
    assert_eq!(first.see(&back).await.place.as_deref(), Some("/you"));
    assert!(first.is_in().await);
    assert!(!elsewhere.is_in().await, "come by the account that is gone");
    // It is nobody's now, and makes a new person.
    ironstar.server.say(|says| says.subject = "other");
    elsewhere.sign_in().await;
    assert_ne!(elsewhere.number().await, first.number().await);
}

#[tokio::test(flavor = "multi_thread")]
async fn signing_out_at_the_server_ends_the_session_here() {
    let ironstar = ironstar().await;
    let mut first = first(&ironstar).await;
    let message = |lie: Lie, change: fn(&mut Value)| {
        let now = Utc::now().timestamp();
        let mut claims = json!({
            "iss": ironstar.server.issuer, "aud": CLIENT, "iat": now, "exp": now + 60,
            "sid": "first",
            "events": { "http://schemas.openid.net/event/backchannel-logout": {} },
        });
        change(&mut claims);
        ironstar.server.sign(lie, &claims)
    };
    let wrong = [
        message(Lie::OtherKey, |_| {}),
        message(Lie::PublicKeyAsSecret, |_| {}),
        message(Lie::None, |c| c["events"] = json!({})),
        message(Lie::None, |c| c["nonce"] = json!("n")),
        message(Lie::None, |c| c["aud"] = json!("another")),
        message(Lie::None, |c| c["sid"] = Value::Null),
        message(Lie::None, |c| c["exp"] = json!(1000)),
        "nonsense".to_owned(),
    ];
    let mut server = Browser::new(&ironstar);
    for token in &wrong {
        let answer = server
            .post("/sign-out/server", &[("logout_token", token)])
            .await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST);
        assert!(first.is_in().await);
    }
    let other = message(Lie::None, |c| c["sid"] = json!("elsewhere"));
    let his = message(Lie::None, |_| {});
    for (token, stays) in [(&other, true), (&his, false)] {
        let answer = server
            .post("/sign-out/server", &[("logout_token", token)])
            .await;
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(first.is_in().await, stays);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn somebody_new_who_comes_twice_at_once_is_one_person() {
    let ironstar = ironstar().await;
    ironstar.server.say(|says| says.subject = "new");
    let (mut a, mut b) = (Browser::new(&ironstar), Browser::new(&ironstar));
    let back_a = a.by_way_of_server("/sign-in", &[]).await;
    let back_b = b.by_way_of_server("/sign-in", &[]).await;
    tokio::join!(a.see(&back_a), b.see(&back_b));
    assert_eq!(a.number().await, b.number().await);
}

/// Two people who may use ironstar.
async fn two(ironstar: &Ironstar) -> (Browser, Browser) {
    let mut ada = first(ironstar).await;
    ironstar.server.say(|says| says.subject = "bob");
    let mut bob = Browser::new(ironstar);
    bob.sign_in().await;
    let give = format!("give use {}", bob.number().await);
    ironstar.server.say(|says| says.subject = FIRST);
    let back = ada.by_way_of_server("/people", &[("wish", &give)]).await;
    ada.see(&back).await;
    assert!(bob.is_in().await);
    (ada, bob)
}

impl Browser {
    async fn json(&mut self, method: Method, place: &str, body: Value) -> (StatusCode, Value) {
        let request = self.request(method, place).json(&body);
        let answer = self.send(request).await;
        (
            answer.status,
            serde_json::from_str(&answer.body).unwrap_or_default(),
        )
    }

    async fn make(&mut self, place: &str, body: Value) -> String {
        let (status, made) = self.json(Method::POST, place, body).await;
        assert_eq!(status, StatusCode::ACCEPTED, "{place}: {made}");
        made["id"].as_str().expect("its id").to_owned()
    }

    async fn get(&mut self, place: &str) -> Value {
        self.json(Method::GET, place, Value::Null).await.1
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_list_is_his_who_has_begun_it() {
    let ironstar = ironstar().await;
    let (mut ada, mut bob) = two(&ironstar).await;
    let bread = ada.make("/todos/api", json!({ "text": "Bread" })).await;
    assert_eq!(ada.get("/todos/api").await["count"], 1);
    assert_eq!(bob.get("/todos/api").await["count"], 0);
    assert!(!bob.see("/todos").await.body.contains("Bread"));

    // What is hers answers him like what does not exist.
    let none = uuid::Uuid::new_v4().to_string();
    for (method, what) in [
        (Method::GET, ""),
        (Method::DELETE, ""),
        (Method::POST, "/complete"),
    ] {
        let mut answers = Vec::new();
        for id in [&bread, &none] {
            let place = format!("/todos/api/{id}{what}");
            let (status, mut said) = bob.json(method.clone(), &place, json!({})).await;
            said["errorId"] = Value::Null;
            answers.push((status, said.to_string().replace(id.as_str(), "ID")));
        }
        assert_eq!(answers[0], answers[1], "{what}");
        assert_ne!(answers[0].0, StatusCode::ACCEPTED);
    }
    assert_eq!(ada.get("/todos/api").await["completedCount"], 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn others_see_a_workspace_when_it_is_public_and_change_nothing() {
    let ironstar = ironstar().await;
    let (mut ada, mut bob) = two(&ironstar).await;
    let new = json!({ "name": "Hers", "visibility": "private", "ownerId": uuid::Uuid::nil() });
    let hers = ada.make("/workspace/api", new).await;
    let listed = ada.get("/workspace/api").await;
    assert_eq!(listed["workspaces"][0]["ownerId"], ada.number().await);
    let dashboard = format!("/workspace/api/{hers}/dashboard");
    let board = ada.make(&dashboard, json!({ "name": "D" })).await;
    let query = format!("/workspace/api/{hers}/query");
    let mut save = json!({ "name": "Q", "sql": "SELECT 1" });
    // Nobody has said on which data.
    let (status, _) = ada.json(Method::POST, &query, save.clone()).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    save["datasetRef"] = "./days".into();
    ada.make(&query, save.clone()).await;

    let places = [
        format!("{dashboard}/{board}"),
        format!("/workspace/api/{hers}/queries"),
    ];
    for (visibility, count, status) in [
        ("private", 0, StatusCode::NOT_FOUND),
        ("public", 1, StatusCode::OK),
        ("private", 0, StatusCode::NOT_FOUND),
    ] {
        let place = format!("/workspace/api/{hers}/visibility");
        ada.json(Method::POST, &place, json!({ "visibility": visibility }))
            .await;
        assert_eq!(bob.get("/workspace/api").await["count"], count);
        for place in &places {
            let (got, said) = bob.json(Method::GET, place, Value::Null).await;
            assert_eq!(got, status, "{visibility} {place} {said}");
        }
        for (what, body) in [
            ("dashboard", json!({ "name": "D" })),
            ("query", save.clone()),
            ("rename", json!({ "newName": "His" })),
            ("visibility", json!({ "visibility": "public" })),
            ("preferences/catalog", json!({ "catalogUri": "x:y" })),
        ] {
            let place = format!("/workspace/api/{hers}/{what}");
            let (status, _) = bob.json(Method::POST, &place, body).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{visibility} {what}");
        }
    }
    // The dashboard is not found under a workspace that it does not belong to.
    let new = json!({ "name": "His", "visibility": "private" });
    let his = bob.make("/workspace/api", new).await;
    // One that was made public while nobody signed in belongs to nobody, and is not shown.
    let log: EventRepository<WorkspaceCommand, WorkspaceEvent> =
        EventRepository::new(ironstar.database.clone());
    let old = WorkspaceCommand::Create {
        workspace_id: WorkspaceId::new(),
        name: "Old".into(),
        owner_id: UserId::from_uuid(uuid::Uuid::nil()),
        visibility: Visibility::Public,
        created_at: Utc::now(),
    };
    log.give(&workspace_decider(), &old.identifier(), &old)
        .await
        .expect("an old one");
    assert_eq!(bob.get("/workspace/api").await["count"], 1, "only his own");
    let (status, _) = bob
        .json(
            Method::GET,
            &format!("/workspace/api/{his}/dashboard/{board}"),
            Value::Null,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test(flavor = "multi_thread")]
async fn everybody_has_his_own_settings_and_catalog() {
    let ironstar = ironstar().await;
    let (mut ada, mut bob) = two(&ironstar).await;
    let preferences = "/workspace/api/user/preferences";
    for (browser, theme) in [(&mut ada, "Dark"), (&mut bob, "Light")] {
        let place = format!("{preferences}/theme");
        browser.make(&place, json!({ "theme": theme })).await;
    }
    assert_eq!(ada.get(preferences).await["theme"], "Dark");
    assert_eq!(bob.get(preferences).await["theme"], "Light");

    let select = json!({ "catalogRef": "ducklake:hers" });
    ada.json(Method::POST, "/analytics/api/catalog/select", select)
        .await;
    let catalog = "/analytics/api/catalog";
    assert_eq!(ada.get(catalog).await["catalogRef"], "ducklake:hers");
    assert_eq!(bob.get(catalog).await["hasCatalog"], false);
}

/// Reads an open stream until it breaks.
async fn until_it_breaks(feed: &mut reqwest::Response) -> String {
    let rest = tokio::time::timeout(Duration::from_secs(5), async {
        let mut rest = String::new();
        loop {
            match feed.chunk().await {
                Ok(Some(more)) => rest += &String::from_utf8_lossy(&more),
                // It must break. By default Datastar does not ask again after an orderly end,
                // and the page would show the old list for ever.
                Ok(None) => break Err(rest),
                Err(_) => break Ok(rest),
            }
        }
    });
    rest.await.expect("in time").expect("a broken connection")
}

/// Reads an open stream until it has said this.
async fn until_it_says(feed: &mut reqwest::Response, what: &str) -> String {
    let said = tokio::time::timeout(Duration::from_secs(20), async {
        let mut said = String::new();
        while !said.contains(what) {
            let more = feed.chunk().await.expect("a stream").expect("no end");
            said += &String::from_utf8_lossy(&more);
        }
        said
    });
    said.await.expect("in time")
}

impl Browser {
    async fn open(&self, feed: &str) -> reqwest::Response {
        let session = &self.cookies["ironstar-session"];
        let feed = self
            .request(Method::GET, feed)
            .header("cookie", format!("ironstar-session={session}"))
            .send()
            .await
            .expect("a stream");
        assert_eq!(feed.status(), StatusCode::OK);
        feed
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_open_page_shows_only_what_is_his_and_only_while_he_may() {
    let ironstar = ironstar().await;
    let (mut ada, mut bob) = two(&ironstar).await;
    let (mut list, mut queries) = (
        bob.open("/todos/api/feed").await,
        bob.open("/analytics/api/feed").await,
    );
    ada.make("/todos/api", json!({ "text": "Hers" })).await;
    bob.make("/todos/api", json!({ "text": "His" })).await;
    for (browser, catalog) in [(&mut ada, "ducklake:hers"), (&mut bob, "ducklake:his")] {
        let select = json!({ "catalogRef": catalog });
        browser
            .json(Method::POST, "/analytics/api/catalog/select", select)
            .await;
    }
    // The program breaks a stream off without what it had not sent yet.
    let seen = until_it_says(&mut list, "His").await;
    let asked = until_it_says(&mut queries, "ducklake:his").await;

    let take = format!("take use {}", bob.number().await);
    let back = ada.by_way_of_server("/people", &[("wish", &take)]).await;
    ada.see(&back).await;
    // Each writes something, so that both streams look at once and not only after a while.
    ada.make("/todos/api", json!({ "text": "Hers too" })).await;
    let refresh = json!({ "datasets": [] });
    ada.json(Method::POST, "/analytics/api/catalog/refresh", refresh)
        .await;
    let list = seen + &until_it_breaks(&mut list).await;
    let queries = asked + &until_it_breaks(&mut queries).await;
    assert!(!list.contains("Hers"), "{list}");
    assert!(!queries.contains("ducklake:hers"), "{queries}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_open_page_gets_nothing_more_after_he_has_signed_out() {
    let ironstar = ironstar().await;
    let (mut ada, _) = two(&ironstar).await;
    let cookies = ada.cookies.clone();
    let mut feed = ada.open("/todos/api/feed").await;
    let first = feed.chunk().await.expect("a look").expect("something");
    assert!(String::from_utf8_lossy(&first).contains("todo-list"));

    let mut other = Browser::new(&ironstar);
    other.cookies = cookies;
    other.sign_in().await;
    ada.post("/sign-out", &[]).await;
    other.make("/todos/api", json!({ "text": "Secret" })).await;
    let rest = until_it_breaks(&mut feed).await;
    assert!(!rest.contains("Secret"), "{rest}");
}

/// What the other program keeps.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct Note(String);
impl EventType for Note {
    fn event_type(&self) -> String {
        "Note".into()
    }
}
impl IsFinal for Note {
    fn is_final(&self) -> bool {
        false
    }
}
const NOTES: Name = Name::new("notes");
type Notes = EventRepository<(), Note>;

/// Another program with the same door: one page and one command. A note that begins with "slow"
/// is written after somebody has opened `/go`.
async fn notes(ironstar: &Ironstar) -> (String, Database, Entrance) {
    let database = Database::in_memory().await.expect("a database");
    database
        .bring_up_to_date(&[
            EVENTS_MIGRATION_SQL,
            SESSIONS_MIGRATION_SQL,
            KEYS_MIGRATION_SQL,
        ])
        .await
        .expect("tables");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("a port");
    let address = format!("http://{}", listener.local_addr().expect("its number"));
    let trusted = Trusted {
        issuer: ironstar.server.issuer.clone(),
        client: CLIENT.into(),
    };
    let entrance = Entrance::SignIn(Arc::new(Door {
        people: People::new(
            &database,
            Some(Account::new(&ironstar.server.issuer, FIRST)),
        ),
        server: SignInServer::new(trusted, SECRET.into()).expect("a client"),
        address: address.clone(),
        name: NOTES,
        look: Box::new(|_, content| maud! { body id="notes" { (content) } }.render()),
        rights: &[
            KeyRight {
                name: "read",
                says: "read the notes",
                short: "read",
                tick: Tick::Set,
            },
            KeyRight {
                name: "write",
                says: "write notes",
                short: "write",
                tick: Tick::Unset,
            },
            // As a field of the form is called.
            KeyRight {
                name: "days",
                says: "count the days",
                short: "count",
                tick: Tick::Unset,
            },
            KeyRight {
                name: "diary",
                says: "read the diary",
                short: "read the diary",
                tick: Tick::OwnOnly,
            },
        ],
    }));
    let log = Notes::new(database.clone());
    let go = Arc::new(tokio::sync::Notify::new());
    let see = {
        let log = log.clone();
        async move |principal: Principal| {
            let log = log.of(principal.actor());
            let all = log.fetch_all_events_by_type("Note");
            let all: Vec<_> = all
                .await
                .expect("notes")
                .into_iter()
                .map(|(n, _)| n.0)
                .collect();
            Ok::<_, StatusCode>(format!("{}: {all:?}", principal.name().expect("a person")))
        }
    };
    let add = {
        let go = Arc::clone(&go);
        async move |principal: Principal, note: String| {
            if note.starts_with("slow") {
                go.notified().await;
            }
            let log = log.of(principal.actor());
            let stream = uuid::Uuid::new_v4().to_string();
            let written = log.decide("Note", &stream, None, |_| Ok::<_, ()>(vec![Note(note)]));
            match written.await {
                Ok(unsaved) => unsaved
                    .save()
                    .await
                    .map(drop)
                    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR),
                Err(GiveError::NoMore) => Err(StatusCode::UNAUTHORIZED),
                Err(_) => Err(StatusCode::INTERNAL_SERVER_ERROR),
            }
        }
    };
    // It says nothing, and ends when he may not stay any more.
    let open = async move |principal: Principal| {
        while principal.may_stay().await {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        Ok::<_, StatusCode>("over")
    };
    // It has read something, and is slow to tell it.
    let late = {
        let go = Arc::clone(&go);
        async move |principal: Principal| {
            let read = async {
                go.notified().await;
                Ok::<_, std::convert::Infallible>("what was read")
            };
            principal
                .still(read)
                .await
                .map_err(|_| StatusCode::UNAUTHORIZED)
        }
    };
    // For people only.
    let own = async move |principal: Principal| principal.name().expect("a person").to_string();
    let (read, write) = (KeyNeeds::Right("read"), KeyNeeds::Right("write"));
    let has = async |principal: Principal| format!("{:?}", principal.key().map(|key| &key.scope));
    let list = List::default()
        .page("/own", own)
        .page("/nobody", async || "whoever forgets to ask who it is")
        .page("/go", async move || go.notify_one())
        .read("/", read, see)
        .read("/has", KeyNeeds::AskedByTheRules, has)
        .read("/diary", KeyNeeds::Right("diary"), async || "Dear diary")
        .read("/open", read, open)
        .read("/late", read, late)
        .command("add", Verb::Post, "/", write, add);
    let app = ironstar_door::open_routes(&entrance)
        .merge(ironstar_door::principal_routes(&entrance))
        .merge(list.router(&entrance));
    tokio::spawn(async move { axum::serve(listener, app).await });
    (address, database, entrance)
}

/// Both are faults of a program, and show when it starts.
#[tokio::test(flavor = "multi_thread")]
async fn a_list_that_cannot_be_right_starts_no_program() {
    let entrance = notes(&ironstar().await).await.2;
    let starts = |list: List<()>| {
        let entrance = entrance.clone();
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| list.router(&entrance))).is_ok()
    };
    let add = |list: List<()>, name, path, right| {
        list.command(name, Verb::Post, path, KeyNeeds::Right(right), async || ())
    };
    let one = || add(List::default(), "add", "/", "write");
    assert!(starts(add(one(), "remove", "/remove", "write")));
    assert!(!starts(add(one(), "add", "/again", "write")));
    assert!(!starts(add(one(), "remove", "/remove", "wirte")));
}

#[tokio::test(flavor = "multi_thread")]
async fn another_program_has_the_same_door() {
    let ironstar = ironstar().await;
    let mut browser = Browser::new(&ironstar);
    browser.address = notes(&ironstar).await.0;

    let request = browser.request(Method::POST, "/").body("not mine");
    assert_eq!(browser.send(request).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        browser.see("/").await.place.as_deref(),
        Some("/sign-in?back=%2F")
    );
    let page = browser.see("/sign-in").await.body;
    assert!(page.starts_with(r#"<body id="notes">"#), "{page}");
    assert!(page.contains("known to notes can"), "{page}");

    ironstar.server.say(|says| says.subject = "bob");
    browser.sign_in().await;
    let page = browser.see("/").await;
    assert_eq!(page.status, StatusCode::FORBIDDEN);
    assert!(
        page.body.contains("the right to use notes yet"),
        "{}",
        page.body
    );
    let request = browser.request(Method::POST, "/").body("not his");
    assert_eq!(browser.send(request).await.status, StatusCode::UNAUTHORIZED);

    ironstar.server.say(|says| says.subject = FIRST);
    browser.sign_in().await;
    let request = browser.request(Method::POST, "/").body("a note");
    assert_eq!(browser.send(request).await.status, StatusCode::OK);
    let number = browser.number().await;
    assert_eq!(
        browser.see("/").await.body,
        format!(r#"{number}: ["a note"]"#)
    );

    // Browsers send cookies to every port of a host.
    assert!(browser.cookies.contains_key("notes-session"));
    browser.address.clone_from(&ironstar.address);
    assert!(!browser.is_in().await);
    // What is refused looks like the program too.
    browser.address = notes(&ironstar).await.0;
    let refused = browser.see("/callback?code=x&state=y").await;
    assert_eq!(refused.status, StatusCode::BAD_REQUEST);
    assert!(refused.body.starts_with(r#"<body id="notes">"#));
}

/// Makes a key on the page, with everything that is asked of him, and gives its text.
async fn make_key(browser: &mut Browser, form: &[(&str, &str)]) -> String {
    let back = browser.by_way_of_server("/keys", form).await;
    let page = browser.see(&back).await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.body);
    let (_, rest) = page.body.split_once("<code>").expect("the key");
    rest.split_once("</code>").expect("its end").0.to_owned()
}

/// A program that shows a key, and no cookie.
struct Agent {
    http: reqwest::Client,
    address: String,
    key: String,
}

impl Agent {
    fn new(address: &str, key: &str) -> Self {
        let http = reqwest::Client::builder().timeout(Duration::from_secs(10));
        Self {
            http: http.build().expect("a client"),
            address: address.to_owned(),
            key: key.to_owned(),
        }
    }

    fn ask(&self, method: Method, place: &str, body: &'static str) -> RequestBuilder {
        let place = format!("{}{place}", self.address);
        self.http
            .request(method, place)
            .bearer_auth(&self.key)
            .body(body)
    }

    async fn gets(&self, method: Method, place: &str, body: &'static str) -> StatusCode {
        let answer = self.ask(method, place, body).send().await;
        answer.expect("an answer").status()
    }

    async fn reads(&self) -> StatusCode {
        self.gets(Method::GET, "/", "").await
    }
}

/// The first person, signed in at the other program, with his passkey.
async fn at_notes(ironstar: &Ironstar) -> (Browser, Database) {
    ironstar.server.say(|says| {
        says.subject = FIRST;
        says.passkey = true;
        says.ago = 0;
    });
    let mut browser = Browser::new(ironstar);
    let (address, database, _) = notes(ironstar).await;
    browser.address = address;
    browser.sign_in().await;
    (browser, database)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_key_does_what_stands_on_its_list_and_is_its_person() {
    let ironstar = ironstar().await;
    let (mut browser, database) = at_notes(&ironstar).await;
    let number = browser.number().await;
    let text = make_key(
        &mut browser,
        &[("name", "painter"), ("may:read", "yes"), ("days", "90")],
    )
    .await;
    let reader = Agent::new(&browser.address, &text);
    let text = make_key(
        &mut browser,
        &[("name", "writer"), ("may:*", "yes"), ("days", "")],
    )
    .await;
    let writer = Agent::new(&browser.address, &text);

    assert_eq!(
        reader.gets(Method::POST, "/", "no").await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        writer.gets(Method::POST, "/", "by a key").await,
        StatusCode::OK
    );
    let answer = reader
        .ask(Method::GET, "/", "")
        .send()
        .await
        .expect("an answer");
    assert_eq!(answer.headers()["cache-control"], "no-store");
    assert_eq!(
        answer.text().await.expect("text"),
        format!(r#"{number}: ["by a key"]"#)
    );

    // What is for people only is closed to every key, also the pages of keys and rights.
    for agent in [&reader, &writer] {
        for (method, place) in [
            (Method::GET, "/own"),
            (Method::GET, "/nobody"),
            (Method::GET, "/keys"),
            (Method::POST, "/keys"),
            (Method::POST, "/keys/end"),
            (Method::GET, "/people"),
            (Method::POST, "/people"),
        ] {
            let got = agent.gets(method.clone(), place, "").await;
            assert_eq!(got, StatusCode::FORBIDDEN, "{method} {place}");
        }
    }
    // No other text is a key, and a cookie does not help who shows one.
    let other = format!("{}z", &text[..text.len() - 1]);
    for wrong in ["", "x", &other, text.trim_start_matches("notes_key_")] {
        let agent = Agent::new(&browser.address, wrong);
        assert_eq!(agent.reads().await, StatusCode::UNAUTHORIZED, "{wrong}");
        let request = browser.request(Method::GET, "/").bearer_auth(wrong);
        assert_eq!(browser.send(request).await.status, StatusCode::UNAUTHORIZED);
    }
    // ironstar itself has no keys yet, and does not know this one.
    let elsewhere = Agent::new(&ironstar.address, &text);
    assert_eq!(
        elsewhere.gets(Method::GET, "/todos/api", "").await,
        StatusCode::UNAUTHORIZED
    );

    // The log says by which key, and nothing in the database is the key.
    let rows = database.rows(
        "SELECT metadata ->> 'key' FROM events WHERE aggregate_type = 'Note'",
        (),
    );
    let by: String = ironstar_database::get(&rows.await.expect("rows")[0], 0).expect("a key");
    assert_eq!(by, KeyText::shown(NOTES, &text).expect("a key").hash().0);
    let sql = "SELECT count(*) FROM events WHERE instr(payload, ?1) OR instr(metadata, ?1) OR instr(aggregate_id, ?1)";
    let rows = database.rows(sql, [text.as_str()]).await.expect("rows");
    assert_eq!(
        ironstar_database::get::<i64>(&rows[0], 0).expect("a number"),
        0
    );
    let page = browser.see("/keys").await.body;
    assert!(page.contains("painter") && page.contains(&by[..8]) && !page.contains(&text));
    assert!(
        page.contains("<ul><li>read the notes</li></ul>"),
        "nothing else: {page}"
    );
}

/// He ticks "everything" alone, or the diary alone, and nothing else of the form.
#[tokio::test(flavor = "multi_thread")]
async fn everything_alone_gives_nothing_that_takes_its_own_tick() {
    let ironstar = ironstar().await;
    let (mut browser, _) = at_notes(&ironstar).await;
    for (ticked, has, diary) in [
        ("may:*", r#"["read", "write", "days"]"#, 403),
        ("may:diary", r#"["diary"]"#, 200),
    ] {
        let form = [("name", "a run"), (ticked, "yes"), ("days", "")];
        let text = make_key(&mut browser, &form).await;
        let agent = Agent::new(&browser.address, &text);
        let answer = agent.ask(Method::GET, "/has", "").send().await;
        let says = answer.expect("an answer").text().await.expect("text");
        assert_eq!(says, format!("Some(Only({has}))"));
        assert_eq!(
            agent.gets(Method::GET, "/diary", "").await,
            diary,
            "{ticked}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_key_is_made_only_after_he_has_proved_that_it_is_he() {
    let ironstar = ironstar().await;
    let (mut browser, _) = at_notes(&ironstar).await;
    let form = [("name", "painter"), ("may:read", "yes"), ("days", "")];
    ironstar.server.say(|says| says.passkey = false);
    let back = browser.by_way_of_server("/keys", &form).await;
    assert_eq!(browser.see(&back).await.status, StatusCode::FORBIDDEN);
    assert!(browser.see("/keys").await.body.contains("You have none"));
    for unclear in [
        vec![("name", " "), ("may:read", "yes"), ("days", "")],
        vec![("name", "painter"), ("days", "")],
        vec![("name", "painter"), ("may:unknown", "yes"), ("days", "")],
        vec![("name", "painter"), ("may:read", "yes"), ("days", "0")],
        vec![("name", "painter"), ("may:read", "yes"), ("days", "soon")],
    ] {
        let answer = browser.post("/keys", &unclear).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{unclear:?}");
    }
}

/// Somebody else than the first, with the right to use the other program and a key of his.
async fn bob_with_a_key(ironstar: &Ironstar, first: &mut Browser) -> (Browser, String, Agent) {
    let mut bob = Browser::new(ironstar);
    bob.address.clone_from(&first.address);
    ironstar.server.say(|says| says.subject = "bob");
    bob.sign_in().await;
    let number = bob.number().await;
    change(ironstar, first, &format!("give use {number}")).await;
    ironstar.server.say(|says| says.subject = "bob");
    let text = make_key(&mut bob, &[("name", "his"), ("may:*", "yes"), ("days", "")]).await;
    let agent = Agent::new(&bob.address, &text);
    assert_eq!(agent.reads().await, StatusCode::OK);
    (bob, number, agent)
}

/// The first one changes a right.
async fn change(ironstar: &Ironstar, first: &mut Browser, wish: &str) {
    ironstar.server.say(|says| says.subject = FIRST);
    let back = first.by_way_of_server("/people", &[("wish", wish)]).await;
    assert_eq!(first.see(&back).await.place.as_deref(), Some("/people"));
}

#[tokio::test(flavor = "multi_thread")]
async fn whoever_loses_his_access_loses_his_keys_for_good() {
    let ironstar = ironstar().await;
    let (mut first, _) = at_notes(&ironstar).await;
    let (mut bob, number, old) = bob_with_a_key(&ironstar, &mut first).await;
    let open = tokio::spawn(old.ask(Method::GET, "/open", "").send());
    change(&ironstar, &mut first, &format!("take use {number}")).await;
    assert_eq!(old.reads().await, StatusCode::UNAUTHORIZED);
    open.await.expect("the open page").expect("ends");
    // All of this happens within a second or two: only the order in the log can tell.
    change(&ironstar, &mut first, &format!("give use {number}")).await;
    assert_eq!(old.reads().await, StatusCode::UNAUTHORIZED);
    // He sees that it opens nothing, and can end it.
    assert!(bob.see("/keys").await.body.contains("does not open now"));
    bob.post("/keys/end", &[]).await;
    assert!(bob.see("/keys").await.body.contains("You have none"));
    ironstar.server.say(|says| says.subject = "bob");
    let text = make_key(
        &mut bob,
        &[("name", "new"), ("may:read", "yes"), ("days", "")],
    )
    .await;
    assert_eq!(
        Agent::new(&bob.address, &text).reads().await,
        StatusCode::OK
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn what_was_under_way_is_not_written_after_the_end() {
    let ironstar = ironstar().await;
    let (mut first, _) = at_notes(&ironstar).await;
    let (mut bob, number, agent) = bob_with_a_key(&ironstar, &mut first).await;
    let slow = |agent: &Agent| {
        let sent = agent.ask(Method::POST, "/", "slow").send();
        tokio::spawn(async move { sent.await.expect("an answer").status() })
    };
    let under_way = async || tokio::time::sleep(Duration::from_millis(300)).await;

    let sent = slow(&agent);
    under_way().await;
    bob.see("/go").await;
    assert_eq!(
        sent.await.expect("sent"),
        StatusCode::OK,
        "nothing has ended"
    );

    // He loses his access between the request and the writing.
    let sent = slow(&agent);
    under_way().await;
    change(&ironstar, &mut first, &format!("take use {number}")).await;
    first.see("/go").await;
    assert_eq!(sent.await.expect("sent"), StatusCode::UNAUTHORIZED);

    // Reading is tried too: he loses his access before he is told what was read.
    change(&ironstar, &mut first, &format!("give use {number}")).await;
    ironstar.server.say(|says| says.subject = "bob");
    let text = make_key(&mut bob, &[("name", "new"), ("may:*", "yes"), ("days", "")]).await;
    let agent = Agent::new(&bob.address, &text);
    let sent = tokio::spawn(agent.ask(Method::GET, "/late", "").send());
    under_way().await;
    change(&ironstar, &mut first, &format!("take use {number}")).await;
    first.see("/go").await;
    let late = sent.await.expect("sent").expect("an answer");
    assert_eq!(late.status(), StatusCode::UNAUTHORIZED);

    // And the key is ended between the two.
    let text = make_key(
        &mut first,
        &[("name", "mine"), ("may:*", "yes"), ("days", "")],
    )
    .await;
    let mine = Agent::new(&first.address, &text);
    let sent = slow(&mine);
    under_way().await;
    let open = tokio::spawn(mine.ask(Method::GET, "/open", "").send());
    let key = KeyText::shown(NOTES, &text).expect("a key").hash().0;
    // Nobody ends the key of somebody else.
    change(&ironstar, &mut first, &format!("give use {number}")).await;
    let refused = bob.post("/keys/end", &[("key", &key)]).await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN);
    assert_eq!(mine.reads().await, StatusCode::OK);
    let ended = first.post("/keys/end", &[("key", &key)]).await;
    assert_eq!(ended.place.as_deref(), Some("/keys"), "{}", ended.body);
    first.see("/go").await;
    assert_eq!(sent.await.expect("sent"), StatusCode::UNAUTHORIZED);
    open.await.expect("the open page").expect("ends");
    assert_eq!(mine.reads().await, StatusCode::UNAUTHORIZED);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_key_ends_at_its_time_and_after_an_older_copy() {
    let ironstar = ironstar().await;
    let (mut first, database) = at_notes(&ironstar).await;
    let text = make_key(
        &mut first,
        &[("name", "mine"), ("may:read", "yes"), ("days", "1")],
    )
    .await;
    let mine = Agent::new(&first.address, &text);
    let people = People::new(
        &database,
        Some(Account::new(&ironstar.server.issuer, FIRST)),
    );
    let key = KeyText::shown(NOTES, &text).expect("a key").hash();
    for (hours, opens) in [(23, true), (25, false)] {
        let then = Utc::now() + chrono::TimeDelta::hours(hours);
        let principal = people.by_key(&key, then).await.expect("the log");
        assert_eq!(principal.is_some(), opens, "after {hours} hours");
    }
    assert_eq!(mine.reads().await, StatusCode::OK);
    assert_eq!(
        people.end_all(Utc::now()).await.expect("ended"),
        2,
        "his session and his key"
    );
    assert_eq!(mine.reads().await, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn without_signing_in_only_this_machine_is_let_in() {
    for others in ["0.0.0.0", "192.168.1.7", "::", "fd00::1"] {
        assert!(Local::at(others.parse().expect("an address")).is_err());
    }
    for own in ["127.0.0.1", "::1"] {
        assert!(Local::at(own.parse().expect("an address")).is_ok());
    }
}
