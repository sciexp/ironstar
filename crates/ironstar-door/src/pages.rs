//! The pages of the door, and what every other page asks first: who is this?
//!
//! - `GET /sign-in`, `POST /sign-in`: the page for signing in, and the way to the server
//! - `GET /callback`: the way back
//! - `POST /sign-out`; `POST /sign-out/server` is what the sign-in server sends when somebody
//!   signs out there
//! - `GET /you`, `POST /you`: his own page, and other accounts for him
//! - `GET /people`, `POST /people`: who may do what
//! - `GET /keys`, `POST /keys`, `POST /keys/end`: his keys, if the program has any

use std::net::IpAddr;
use std::sync::Arc;

use axum::Router;
use axum::extract::{Extension, Form, FromRef, FromRequestParts, Query, Request, State};
use axum::http::header::{ACCEPT, AUTHORIZATION, CACHE_CONTROL, WWW_AUTHENTICATE};
use axum::http::request::Parts;
use axum::http::{Method, StatusCode};
use axum::middleware::{Next, from_fn_with_state, map_response_with_state};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{MethodRouter, get, post};
use axum_extra::extract::CookieJar;
use axum_extra::extract::cookie::{Cookie, SameSite};
use chrono::Utc;
use hypertext::prelude::*;
use hypertext::{Raw, Rendered};
use ironstar_event_store::Actor;
use ironstar_session::{
    self as session, Account, Asked, ByKey, Entry, Giver, LinkRefusal, Needs, NotTaken, Purpose,
    Right, RightCommand, RightRefusal, UserId, Way, may, what_it_has,
};
use serde::Deserialize;
use tracing::Span;
use uuid::Uuid;

use crate::key_pages::{self, KeyRight, declared};
use crate::keys::{HisKey, KeyText, StillOpen, sha256};
use crate::people::{Known, People, PeopleError};
use crate::server::{ServerError, SignInServer};

/// How a page of this program looks around its content: from the first line of the HTML to the last.
/// It gets the title of the page as plain text, and then the content.
pub type Look = Box<dyn Fn(&str, Raw<String>) -> Rendered<String> + Send + Sync>;

/// What a program is called, on the pages of its door and in the names of its cookies.
#[derive(Clone, Copy, Debug)]
pub struct Name(pub(crate) &'static str);

impl Name {
    /// # Panics
    ///
    /// When it has anything but small letters, digits and hyphens: browsers would not keep the
    /// cookies.
    #[must_use]
    pub const fn new(name: &'static str) -> Self {
        let mut rest = name.as_bytes();
        assert!(!rest.is_empty(), "a program needs a name");
        while let [first, more @ ..] = rest {
            assert!(
                matches!(first, b'a'..=b'z' | b'0'..=b'9' | b'-'),
                "only small letters, digits and hyphens"
            );
            rest = more;
        }
        Self(name)
    }
}

/// How somebody comes in.
#[derive(Clone)]
pub enum Entrance {
    SignIn(Arc<Door>),
    /// Nobody is asked: whoever reaches the program is [`Principal::local`].
    Local(Local),
}

impl Entrance {
    /// Whether some key could have this right. A door without rights gives out no keys at all.
    pub(crate) fn may_give(&self, right: &str) -> bool {
        match self {
            Self::SignIn(door) => {
                door.rights.is_empty() || door.rights.iter().any(|known| known.name == right)
            }
            Self::Local(_) => true,
        }
    }
}

/// The program listens on its own machine only.
#[derive(Clone, Copy, Debug)]
pub struct Local(());

/// Other machines could reach the program, and nobody would be asked who he is.
#[derive(Clone, Copy, Debug, thiserror::Error)]
#[error("other machines can reach {0}, and nobody would have to sign in")]
pub struct NotLocal(IpAddr);

impl Local {
    /// # Errors
    ///
    /// When the program listens at an address that other machines can reach.
    pub fn at(listens: IpAddr) -> Result<Self, NotLocal> {
        if listens.is_loopback() {
            Ok(Self(()))
        } else {
            Err(NotLocal(listens))
        }
    }
}

/// Everything for signing in.
pub struct Door {
    pub people: People,
    pub server: SignInServer,
    /// Where browsers find the program, like `https://ironstar.example.org`.
    pub address: String,
    pub name: Name,
    pub look: Look,
    /// What a key of this program can be allowed. Without any it has no keys.
    pub rights: &'static [KeyRight],
}

impl Door {
    /// The host of the address, with its port if it names one: for
    /// [`own_pages_only`](crate::own_pages_only).
    #[must_use]
    pub fn host(&self) -> Option<&str> {
        self.address.split_once("://").map(|(_, host)| host)
    }

    fn back(&self) -> String {
        format!("{}/callback", self.address)
    }

    /// Browsers send a cookie with `__Host-` only encrypted, and take it from no other name
    /// of the same domain.
    fn cookie(&self, name: &str) -> String {
        if self.address.starts_with("https:") {
            format!("__Host-{}-{name}", self.name.0)
        } else {
            format!("{}-{name}", self.name.0)
        }
    }

    /// `Lax`, because the browser comes back from the server's address.
    fn set(&self, name: &str, value: String, lasts: chrono::TimeDelta) -> Cookie<'static> {
        Cookie::build((self.cookie(name), value))
            .path("/")
            .http_only(true)
            .secure(self.address.starts_with("https:"))
            .same_site(SameSite::Lax)
            .max_age(cookie::time::Duration::seconds(lasts.num_seconds()))
            .build()
    }

    fn unset(&self, name: &str) -> Cookie<'static> {
        self.set(name, String::new(), chrono::TimeDelta::zero())
    }

    fn token(&self, jar: &CookieJar) -> Option<String> {
        jar.get(&self.cookie(SESSION))
            .map(|cookie| cookie.value().to_owned())
    }

    pub(crate) fn page(&self, title: &str, content: impl Renderable) -> Response {
        let content = Raw::dangerously_create(content.render().into_inner());
        let html = (self.look)(title, content).into_inner();
        ([(CACHE_CONTROL, "no-store")], Html(html)).into_response()
    }

    pub(crate) async fn send_to_server(
        &self,
        jar: CookieJar,
        purpose: Purpose,
        back: &str,
    ) -> Result<Response, DoorError> {
        let asked = self.people.ask(purpose, back, Utc::now()).await?;
        let page = self.server.sign_in_page(&asked, &self.back()).await?;
        let jar = jar.add(self.set(ASKED, asked.state, Asked::LASTS));
        Ok((jar, Redirect::to(page.as_str())).into_response())
    }
}

const SESSION: &str = "session";
const ASKED: &str = "asked";

/// Who asks for something. He has the right to use the program.
///
/// Whoever comes by a key gets no further than to what a [`List`](crate::List) has for keys.
#[derive(Clone)]
pub struct Principal {
    pub person: UserId,
    pub rights: Vec<Right>,
    seen: Option<(Arc<Door>, Seen)>,
}

/// By what the door has known him.
#[derive(Clone)]
enum Seen {
    /// The text in his browser's cookie.
    Browser(String),
    Key(ByKey),
}

impl Principal {
    /// The one person there is when nobody signs in.
    #[must_use]
    pub fn local() -> Self {
        Self {
            person: UserId::from_uuid(Uuid::nil()),
            rights: vec![Right::Use],
            seen: None,
        }
    }

    /// The key by which he came. On a page he has none.
    #[must_use]
    pub fn key(&self) -> Option<&ByKey> {
        match &self.seen {
            Some((_, Seen::Key(by))) => Some(by),
            _ => None,
        }
    }

    /// Whether somebody can come now by a key of his that has this right. Nothing, where nobody has a
    /// key: nobody signs in, or the program gives out none.
    ///
    /// # Errors
    ///
    /// When the log cannot be read.
    pub async fn has_key_for(&self, right: &str) -> Result<Option<bool>, PeopleError> {
        let Some((door, _)) = &self.seen else {
            return Ok(None);
        };
        if door.rights.is_empty() {
            return Ok(None);
        }
        let keys = door.people.keys_of(self.person, Utc::now()).await?;
        let has = |his: &HisKey| {
            his.opens && what_it_has(declared(door.rights), &his.is.scope).has(right)
        };
        Ok(Some(keys.iter().any(has)))
    }

    /// What tells this sign-in, or this key, from every other one, also of the same person. It opens
    /// nothing, and stays the same as long as they last. While nobody signs in, all have the same one.
    #[must_use]
    pub fn mark(&self) -> String {
        let text = match &self.seen {
            None => "",
            Some((_, Seen::Browser(token))) => token,
            Some((_, Seen::Key(by))) => &by.key.0,
        };
        // The word before it makes this another hash than the one by which the door knows it.
        sha256(&format!("mark {text}"))
    }

    /// By which name the log knows him. While nobody signs in, nothing is written of a person.
    #[must_use]
    pub fn name(&self) -> Option<Arc<str>> {
        self.seen.as_ref().map(|_| self.person.to_string().into())
    }

    /// For whom the log is read and written. By a key it is asked again whether the key is still
    /// good, in the step that writes. By a session it is not: what a signed-in person has typed
    /// must not be lost because his session ends in that moment. A key belongs to a program,
    /// which can send again.
    #[must_use]
    pub fn actor(&self) -> Actor {
        let Some((door, seen)) = &self.seen else {
            return Actor::default();
        };
        let person = Actor::person(self.person.to_string());
        match seen {
            Seen::Browser(_) => person,
            Seen::Key(by) => person.by(Arc::new(StillOpen {
                key: by.key.clone(),
                named: door.people.named.clone(),
            })),
        }
    }

    /// What an open page gets next, if he may still see it. `next` must only read, because it
    /// runs before it is asked whether he may.
    ///
    /// # Errors
    ///
    /// When he may not, or `next` fails.
    pub async fn still<T, E>(
        &self,
        next: impl Future<Output = Result<T, E>>,
    ) -> Result<T, NoMore<E>> {
        // Asked after reading, so that he is told nothing that came once he was gone. Asking before
        // it as well would not help: reading has no effect, and he does not learn what was read.
        let next = next.await;
        if self.may_stay().await {
            Ok(next?)
        } else {
            Err(NoMore::Gone)
        }
    }

    /// Whether he may still be here. An open page asks this again and again, because it can
    /// outlast his session, or his right.
    pub async fn may_stay(&self) -> bool {
        let now = Utc::now();
        match &self.seen {
            None => true,
            Some((door, Seen::Browser(token))) => matches!(
                door.people.entry(Some(token), now).await,
                Ok(Entry::In(person, _)) if person == self.person
            ),
            Some((door, Seen::Key(by))) => {
                matches!(door.people.by_key(&by.key, now).await, Ok(Some(_)))
            }
        }
    }
}

/// Why an open page gets nothing more.
#[derive(Debug, thiserror::Error)]
pub enum NoMore<E> {
    #[error("he has signed out, or has no right any more")]
    Gone,
    #[error(transparent)]
    Failed(#[from] E),
}

/// A route that nobody guards answers nobody.
impl<S: Send + Sync> FromRequestParts<S> for Principal {
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, StatusCode> {
        let principal = parts.extensions.get::<Self>().cloned();
        principal.ok_or(StatusCode::UNAUTHORIZED)
    }
}

/// Something that reads and writes the log for a person.
pub trait ForPrincipal {
    #[must_use]
    fn of(self, principal: &Principal) -> Self;
}

/// A part of the state that sees what the principal owns, and nothing else.
pub struct Mine<T>(pub T);

impl<S, T> FromRequestParts<S> for Mine<T>
where
    S: Send + Sync,
    T: ForPrincipal + FromRef<S>,
{
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, StatusCode> {
        let principal = Principal::from_request_parts(parts, state).await?;
        Ok(Self(T::from_ref(state).of(&principal)))
    }
}

/// Lets in who may use the program. A browser that asks for a page is shown where to sign in,
/// or, with 403, that he has no right yet. Whatever a page asks for by itself gets 401 in both
/// cases. Whoever comes by a key is refused, also where the handler asks for nobody.
pub(crate) async fn guard(
    State(entrance): State<Entrance>,
    jar: CookieJar,
    request: Request,
    next: Next,
) -> Response {
    guarded(entrance, &jar, request, next, KeyNeeds::PeopleOnly).await
}

/// What a key has to have for a route.
#[derive(Clone, Copy, Debug)]
pub enum KeyNeeds {
    /// This right.
    Right(&'static str),
    /// It is not known before the command is read. The program's own rules ask [`Principal::key`]
    /// what he may do.
    AskedByTheRules,
    /// No key gets in, whatever it has: this belongs to a page, or is for his own hand.
    PeopleOnly,
}

/// Lets in people, and keys that have what is needed.
pub(crate) fn for_keys<S: Clone + Send + Sync + 'static>(
    entrance: &Entrance,
    needs: KeyNeeds,
    command: Option<&'static str>,
    route: MethodRouter<S>,
) -> MethodRouter<S> {
    let state = (entrance.clone(), needs, command);
    route.route_layer(from_fn_with_state(state, guard_for_keys))
}

async fn guard_for_keys(
    State((entrance, needs, command)): State<(Entrance, KeyNeeds, Option<&'static str>)>,
    jar: CookieJar,
    request: Request,
    next: Next,
) -> Response {
    if let Some(command) = command {
        Span::current().record("app.command", command);
    }
    guarded(entrance, &jar, request, next, needs).await
}

async fn guarded(
    entrance: Entrance,
    jar: &CookieJar,
    mut request: Request,
    next: Next,
    keys: KeyNeeds,
) -> Response {
    let door = match entrance {
        Entrance::SignIn(door) => door,
        Entrance::Local(_) => {
            Span::current().record("app.way", "local");
            request.extensions_mut().insert(Principal::local());
            return next.run(request).await;
        }
    };
    let answer = let_in(Arc::clone(&door), jar, request, next, keys).await;
    match answer {
        Ok(answer) => answer,
        Err(why) => refusal(State(door), why.into_response()).await,
    }
}

async fn let_in(
    door: Arc<Door>,
    jar: &CookieJar,
    mut request: Request,
    next: Next,
    keys: KeyNeeds,
) -> Result<Response, DoorError> {
    if let Some(shown) = request.headers().get(AUTHORIZATION) {
        let text = shown.to_str().ok().and_then(|s| s.strip_prefix("Bearer "));
        let text = text.and_then(|text| KeyText::shown(door.name, text));
        return by_key(door, text, request, next, keys).await;
    }
    let token = door.token(jar);
    match door.people.entry(token.as_deref(), Utc::now()).await? {
        Entry::In(person, rights) => {
            Span::current().record("app.way", "page");
            let seen = token.map(|token| (door, Seen::Browser(token)));
            let principal = Principal {
                person,
                rights,
                seen,
            };
            request.extensions_mut().insert(principal);
            Ok(not_kept(next.run(request).await))
        }
        _ if !wants_a_page(&request) => Ok(StatusCode::UNAUTHORIZED.into_response()),
        Entry::SignIn => {
            let back = request
                .uri()
                .path_and_query()
                .map_or("/", |path| path.as_str());
            let mut page = "/sign-in?back=".to_owned();
            page.extend(url::form_urlencoded::byte_serialize(back.as_bytes()));
            Ok(Redirect::to(&page).into_response())
        }
        Entry::NoRight(person) => Ok((
            StatusCode::FORBIDDEN,
            door.page(
                NO_RIGHT,
                no_right(door.name.0, person, &door.people.accounts_of(person).await?),
            ),
        )
            .into_response()),
    }
}

/// Nobody after him at the same browser gets the answer from its memory.
fn not_kept(mut answer: Response) -> Response {
    let headers = answer.headers_mut();
    let no_store = http::HeaderValue::from_static("no-store");
    headers.entry(CACHE_CONTROL).or_insert(no_store);
    answer
}

/// Whoever shows a key, good or not, is not looked for by his cookie.
async fn by_key(
    door: Arc<Door>,
    text: Option<KeyText>,
    mut request: Request,
    next: Next,
    keys: KeyNeeds,
) -> Result<Response, DoorError> {
    let now = Utc::now();
    let arrived = match text {
        Some(text) if !door.rights.is_empty() => door.people.by_key(&text.hash(), now).await?,
        _ => None,
    };
    let Some((person, mut by)) = arrived else {
        let why = [(WWW_AUTHENTICATE, "Bearer")];
        return Ok((StatusCode::UNAUTHORIZED, why).into_response());
    };
    Span::current().record("app.way", "key");
    by.scope = what_it_has(declared(door.rights), &by.scope);
    let way = Way::Key(by.clone());
    let enough = match keys {
        KeyNeeds::PeopleOnly => false,
        KeyNeeds::Right(right) => may(person, &way, "", Needs::Right(right)),
        KeyNeeds::AskedByTheRules => true,
    };
    if !enough {
        return Ok(StatusCode::FORBIDDEN.into_response());
    }
    if let Err(e) = door.people.used(&by.key, now).await {
        tracing::warn!(error = %e, "Could not note that a key was used");
    }
    // Whatever rights he has to change the rights of others, a key of his has none of them.
    let principal = Principal {
        person,
        rights: vec![Right::Use],
        seen: Some((door, Seen::Key(by))),
    };
    request.extensions_mut().insert(principal);
    Ok(not_kept(next.run(request).await))
}

/// Whether a browser asks for a page. What a page asks for by itself has a header from Datastar.
fn wants_a_page(request: &Request) -> bool {
    let accepts = request.headers().get(ACCEPT);
    request.method() == Method::GET
        && !request.headers().contains_key("datastar-request")
        && accepts.is_some_and(|accepts| {
            accepts
                .to_str()
                .is_ok_and(|accepts| accepts.contains("text/html"))
        })
}

#[derive(Debug, thiserror::Error)]
pub enum DoorError {
    #[error(transparent)]
    People(#[from] PeopleError),
    #[error(transparent)]
    Server(#[from] ServerError),
    #[error("the sign-in server did not let him in: {0}")]
    Refused(String),
    #[error("the account is his already")]
    HisAlready,
    #[error("the user does not have the right for this")]
    NoRight,
    #[error("the request for a key is incomplete or invalid")]
    KeyUnclear,
    #[error("the request for a key combines everything with single rights")]
    KeyOfBothKinds,
}

impl From<NotTaken> for DoorError {
    fn from(why: NotTaken) -> Self {
        Self::People(why.into())
    }
}

impl IntoResponse for DoorError {
    fn into_response(self) -> Response {
        tracing::warn!(error = %self, "Refused a request for sign-in, an account, a right or a key");
        let (status, says) = match &self {
            Self::People(PeopleError::NotTaken(NotTaken::NoProof)) => (
                StatusCode::FORBIDDEN,
                "This needs a new sign-in by yourself with a second factor, such as a passkey. Nothing was changed.",
            ),
            Self::People(PeopleError::NotTaken(NotTaken::TooLate)) => {
                (StatusCode::BAD_REQUEST, "Signing in took too long.")
            }
            Self::People(PeopleError::NotTaken(_)) => (
                StatusCode::BAD_REQUEST,
                "This answer from the sign-in server is not valid for a sign-in in this browser. Please sign in again.",
            ),
            Self::People(PeopleError::Link(LinkRefusal::SomeoneElses)) => (
                StatusCode::CONFLICT,
                "This account belongs to someone else here.",
            ),
            Self::People(PeopleError::Right(RightRefusal::Yourself)) => (
                StatusCode::CONFLICT,
                "You cannot take from yourself the right to give rights. Somebody else who has it can.",
            ),
            Self::People(PeopleError::OnlyAccount) => (
                StatusCode::CONFLICT,
                "This is the only account by which you can come in.",
            ),
            Self::HisAlready => (StatusCode::CONFLICT, "This account is yours already."),
            Self::People(PeopleError::NotAllowed) | Self::NoRight => {
                (StatusCode::FORBIDDEN, "You may not do this.")
            }
            Self::KeyUnclear | Self::People(PeopleError::Key(_)) => (
                StatusCode::BAD_REQUEST,
                "A key needs a name, something that it may do, and an end that is still to come. Nothing was made.",
            ),
            Self::KeyOfBothKinds => (
                StatusCode::BAD_REQUEST,
                "“Everything that you may” does not include every right: some have to be ticked separately. For a key that has both, tick each right by itself. Nothing was made.",
            ),
            Self::People(_) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "There was an error in the program.",
            ),
            Self::Server(ServerError::Signature(_)) => (
                StatusCode::BAD_REQUEST,
                "This answer was not signed by the sign-in server.",
            ),
            Self::Server(_) => (
                StatusCode::BAD_GATEWAY,
                "The sign-in server does not answer as it should. Try again in a minute.",
            ),
            Self::Refused(_) => (
                StatusCode::FORBIDDEN,
                "The sign-in server did not let you in.",
            ),
        };
        let mut answer = (status, says).into_response();
        answer.extensions_mut().insert(Says(says));
        answer
    }
}

/// Why somebody is not let in. The page for it is made where the door is known.
#[derive(Clone, Copy)]
struct Says(&'static str);

async fn refusal(State(door): State<Arc<Door>>, answer: Response) -> Response {
    let Some(Says(says)) = answer.extensions().get().copied() else {
        return answer;
    };
    let content = maud! {
        main class="center stack" {
            h1 { "Not signed in" }
            p role="alert" { (says) }
            p { a href="/sign-in" { "Sign in" } }
        }
    };
    (answer.status(), door.page("Not signed in", content)).into_response()
}

/// The routes that everybody reaches.
pub fn open_routes<S: Clone + Send + Sync + 'static>(entrance: &Entrance) -> Router<S> {
    let routes = Router::new()
        .route("/sign-in", get(sign_in_page).post(sign_in))
        .route("/callback", get(callback))
        .route("/sign-out", post(sign_out))
        .route("/sign-out/server", post(signed_out_there))
        .route("/you", get(you).post(change_accounts));
    with(entrance, routes)
}

/// The door's own routes for principals. They are guarded already.
pub fn principal_routes<S: Clone + Send + Sync + 'static>(entrance: &Entrance) -> Router<S> {
    let mut routes = Router::new().route("/people", get(people).post(change_right));
    if let Entrance::SignIn(door) = entrance
        && !door.rights.is_empty()
    {
        routes = routes
            .route("/keys", get(key_pages::page).post(key_pages::make))
            .route("/keys/end", post(key_pages::end));
    }
    let guarded = routes.route_layer(from_fn_with_state(entrance.clone(), guard));
    with(entrance, guarded)
}

fn with<S: Clone + Send + Sync + 'static>(entrance: &Entrance, routes: Router<S>) -> Router<S> {
    match entrance {
        Entrance::SignIn(door) => routes
            .layer(map_response_with_state(Arc::clone(door), refusal))
            .layer(Extension(Arc::clone(door))),
        Entrance::Local(_) => Router::new(),
    }
}

#[derive(Deserialize)]
struct Back {
    #[serde(default)]
    back: String,
}

async fn sign_in_page(
    Extension(door): Extension<Arc<Door>>,
    Query(Back { back }): Query<Back>,
) -> Response {
    let name = door.name.0;
    let content = maud! {
        main class="center stack" {
            h1 { "Sign in" }
            p { "Only people who are known to " (name) " can come in." }
            form method="post" action="/sign-in" {
                input type="hidden" name="back" value=(session::own_page(&back));
                button class="button filled" type="submit" { "Sign in" }
            }
        }
    };
    door.page("Sign in", content)
}

async fn sign_in(
    Extension(door): Extension<Arc<Door>>,
    jar: CookieJar,
    Form(Back { back }): Form<Back>,
) -> Result<Response, DoorError> {
    door.send_to_server(jar, Purpose::Enter, &back).await
}

#[derive(Deserialize)]
struct Answer {
    #[serde(default)]
    state: String,
    code: Option<String>,
    error: Option<String>,
}

async fn callback(
    Extension(door): Extension<Arc<Door>>,
    jar: CookieJar,
    Query(answer): Query<Answer>,
) -> Result<Response, DoorError> {
    let now = Utc::now();
    let browser = jar
        .get(&door.cookie(ASKED))
        .map(|cookie| cookie.value().to_owned())
        .unwrap_or_default();
    let asked = door.people.take_back(&browser, &answer.state, now).await?;
    let jar = jar.add(door.unset(ASKED));
    let Some(code) = answer.code else {
        return Err(DoorError::Refused(answer.error.unwrap_or_default()));
    };

    let token = door.server.exchange(&code, &asked, &door.back()).await?;
    let account = token.check(door.server.trusted(), &asked, Utc::now())?;
    let jar = match &asked.purpose {
        Purpose::Enter => {
            let person = door.people.came(&account, None).await?;
            if let Some(before) = door.token(&jar) {
                door.people.end_session(&before, now).await?;
            }
            let session = door
                .people
                .begin_session(person, account, token.session, now)
                .await?;
            jar.add(door.set(SESSION, session, session::LASTS))
        }
        Purpose::Link(_) => {
            let here = known(&door, &jar).await?.map(|(person, _)| person);
            let person = asked.purpose.link_to(here)?;
            if door.people.owner(&account).await? == person {
                return Err(DoorError::HisAlready);
            }
            door.people.came(&account, person).await?;
            jar
        }
        Purpose::Prove(person, _) => {
            let owner = door.people.owner(&account).await?;
            let wish = asked.purpose.proved(owner).ok_or(NotTaken::NoProof)?;
            // Read again: he may have lost them while he was at the server.
            let rights = door.people.rights_of(*person).await?;
            if let Some(new) = wish.strip_prefix(key_pages::KEY) {
                if !rights.contains(&Right::Use) || door.rights.is_empty() {
                    return Err(DoorError::NoRight);
                }
                let page = key_pages::made(&door, *person, wish, new).await?;
                return Ok((jar, page).into_response());
            }
            match Wish::of(wish, *person, &rights).ok_or(DoorError::NoRight)? {
                Wish::Right(command) => door.people.change(&command).await?,
                Wish::Unlink(account) => door.people.unlink(&account, *person, now).await?,
                // Now he may bring another account.
                Wish::Link => {
                    return door
                        .send_to_server(jar, Purpose::Link(*person), &asked.back)
                        .await;
                }
            }
            jar
        }
    };
    Ok((jar, Redirect::to(session::own_page(&asked.back))).into_response())
}

async fn sign_out(
    Extension(door): Extension<Arc<Door>>,
    jar: CookieJar,
) -> Result<Response, DoorError> {
    if let Some(token) = door.token(&jar) {
        door.people.end_session(&token, Utc::now()).await?;
    }
    let jar = jar.add(door.unset(SESSION));
    let page = door.server.sign_out_page().await;
    let page = page.as_ref().map_or("/sign-in", |page| page.as_str());
    Ok((jar, Redirect::to(page)).into_response())
}

#[derive(Deserialize)]
struct Message {
    logout_token: String,
}

/// Nobody needs a session for this: the server's signature is what counts.
async fn signed_out_there(
    Extension(door): Extension<Arc<Door>>,
    Form(Message { logout_token }): Form<Message>,
) -> Response {
    let no_store = [(CACHE_CONTROL, "no-store")];
    let said = match door.server.signed_out(&logout_token).await {
        Ok(said) if said.is_for(door.server.trusted()) => said,
        Ok(_) => return (StatusCode::BAD_REQUEST, no_store).into_response(),
        Err(e) => {
            tracing::warn!(error = %e, "Could not verify a logout token");
            return (StatusCode::BAD_REQUEST, no_store).into_response();
        }
    };
    match door
        .people
        .signed_out_there(&said, door.server.trusted(), Utc::now())
        .await
    {
        Ok(ended) => {
            tracing::info!(ended, "Somebody has signed out at the sign-in server");
            (StatusCode::OK, no_store).into_response()
        }
        Err(e) => {
            tracing::error!(error = %e, "Could not end the sessions of somebody who signed out");
            (StatusCode::INTERNAL_SERVER_ERROR, no_store).into_response()
        }
    }
}

/// Who asks, also when he has no right to use the program.
async fn known(door: &Door, jar: &CookieJar) -> Result<Option<(UserId, Vec<Right>)>, DoorError> {
    let token = door.token(jar);
    Ok(
        match door.people.entry(token.as_deref(), Utc::now()).await? {
            Entry::SignIn => None,
            Entry::NoRight(person) => Some((person, Vec::new())),
            Entry::In(person, rights) => Some((person, rights)),
        },
    )
}

async fn you(Extension(door): Extension<Arc<Door>>, jar: CookieJar) -> Result<Response, DoorError> {
    let Some((person, rights)) = known(&door, &jar).await? else {
        return Ok(Redirect::to("/sign-in?back=/you").into_response());
    };
    if rights.is_empty() {
        let accounts = door.people.accounts_of(person).await?;
        return Ok(door.page(NO_RIGHT, no_right(door.name.0, person, &accounts)));
    }
    let accounts = door.people.accounts_of(person).await?;
    let has_keys = !door.rights.is_empty();
    let content = maud! {
        main class="center stack" {
            h1 { "You" }
            p { "Your number here is " code { (person.to_string()) } "." }
            @if rights.contains(&Right::GiveRights) {
                p { a href="/people" { "Who may do what" } }
            }
            @if has_keys { p { a href="/keys" { "Your keys" } } }
            h2 { "Accounts by which you come in" }
            ul class="stack" {
                @for account in &accounts {
                    li class="cluster" {
                        code { (&account.subject) }
                        @if accounts.len() > 1 {
                            (wish_button("/you", &format!("unlink {}", account.stream()), "Take off"))
                        }
                    }
                }
            }
            (wish_button("/you", "link", "Add another account"))
            p { "Both ask for your second factor first, such as a passkey." }
            (sign_out_button())
        }
    };
    Ok(door.page("You", content))
}

/// A button for something that has to be proved.
fn wish_button(page: &str, wish: &str, says: &str) -> impl Renderable {
    maud! {
        form method="post" action=(page) {
            input type="hidden" name="wish" value=(wish);
            button class="button outlined" type="submit" { (says) }
        }
    }
}

fn sign_out_button() -> impl Renderable {
    maud! {
        form method="post" action="/sign-out" {
            button class="button outlined" type="submit" { "Sign out" }
        }
    }
}

const NO_RIGHT: &str = "You are signed in";

fn no_right(name: &str, person: UserId, accounts: &[Account]) -> impl Renderable {
    maud! {
        main class="center stack" {
            h1 { (NO_RIGHT) }
            p { "Nobody has given you the right to use " (name) " yet." }
            p { "Whoever gives it needs your number: " code { (person.to_string()) } }
            p {
                "Your account at the sign-in server: "
                @for account in accounts { code { (&account.subject) } " " }
                "Whoever gives you the right may ask for it."
            }
            (sign_out_button())
        }
    }
}

async fn change_accounts(
    Extension(door): Extension<Arc<Door>>,
    jar: CookieJar,
    Form(Wanted { wish }): Form<Wanted>,
) -> Result<Response, DoorError> {
    let (person, rights) = known(&door, &jar).await?.ok_or(DoorError::NoRight)?;
    match Wish::of(&wish, person, &rights) {
        Some(Wish::Link | Wish::Unlink(_)) => {
            door.send_to_server(jar, Purpose::Prove(person, wish), "/you")
                .await
        }
        _ => Err(DoorError::NoRight),
    }
}

async fn people(
    Extension(door): Extension<Arc<Door>>,
    principal: Principal,
) -> Result<Response, DoorError> {
    if !principal.rights.contains(&Right::GiveRights) {
        return Err(DoorError::NoRight);
    }
    let everybody = door.people.everybody().await?;
    let has_keys = !door.rights.is_empty();
    let name = door.name.0;
    let content = maud! {
        main class="center stack" {
            h1 { "Who may do what" }
            p { "Everybody who has signed in at least once. Each change asks for your second factor, such as a passkey." }
            @if has_keys { p { "Whoever loses the right to use " (name) " loses his keys for good. When he gets it back, he makes new ones." } }
            table {
                thead { tr { th { "Number" } th { "Use " (name) } th { "Give rights" } } }
                tbody {
                    @for known in &everybody {
                        tr {
                            td {
                                code { (known.person.to_string()) }
                                @if known.person == principal.person { " (you)" }
                            }
                            td { (right_button(known, Right::Use)) }
                            td { (right_button(known, Right::GiveRights)) }
                        }
                    }
                }
            }
        }
    };
    Ok(door.page("Who may do what", content))
}

fn right_button(known: &Known, right: Right) -> impl Renderable {
    let has = known.rights.contains(&right);
    let named = known.named;
    let change = if has { "take" } else { "give" };
    let wish = format!("{change} {} {}", right_name(right), known.person);
    maud! {
        @if named {
            "Always, by the settings"
        } @else {
            @if has { "Yes " } @else { "No " }
            (wish_button("/people", &wish, if has { "Take" } else { "Give" }))
        }
    }
}

fn right_name(right: Right) -> &'static str {
    match right {
        Right::Use => "use",
        Right::GiveRights => "give-rights",
    }
}

/// What somebody has to prove himself for. While he is at the server it is kept as a text:
/// `give use <number>`, `link`, `unlink <account>`.
enum Wish {
    Right(RightCommand),
    Link,
    Unlink(Account),
}

impl Wish {
    fn of(text: &str, person: UserId, rights: &[Right]) -> Option<Self> {
        match text.split(' ').collect::<Vec<_>>()[..] {
            ["link"] => Some(Self::Link),
            ["unlink", issuer, subject] => Some(Self::Unlink(Account::new(issuer, subject))),
            [change, right, whose] => {
                let giver = Giver::of(person, rights)?;
                let right = [Right::Use, Right::GiveRights]
                    .into_iter()
                    .find(|known| right_name(*known) == right)?;
                let person = UserId::from_uuid(whose.parse().ok()?);
                match change {
                    "give" => Some(RightCommand::Give {
                        person,
                        right,
                        giver,
                    }),
                    "take" => Some(RightCommand::Take {
                        person,
                        right,
                        giver,
                    }),
                    _ => None,
                }
                .map(Self::Right)
            }
            _ => None,
        }
    }
}

#[derive(Deserialize)]
struct Wanted {
    wish: String,
}

async fn change_right(
    Extension(door): Extension<Arc<Door>>,
    principal: Principal,
    jar: CookieJar,
    Form(Wanted { wish }): Form<Wanted>,
) -> Result<Response, DoorError> {
    match Wish::of(&wish, principal.person, &principal.rights) {
        Some(Wish::Right(_)) => {
            door.send_to_server(jar, Purpose::Prove(principal.person, wish), "/people")
                .await
        }
        _ => Err(DoorError::NoRight),
    }
}
