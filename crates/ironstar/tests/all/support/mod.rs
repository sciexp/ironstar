//! A sign-in server that is made up, and does what it is told: also lie.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use aws_lc_rs::signature::{Ed25519KeyPair, KeyPair};
use axum::extract::{Form, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::Utc;
use jsonwebtoken::{Algorithm, EncodingKey, Header};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub const CLIENT: &str = "ironstar";
pub const SECRET: &str = "a secret";
const KEY: &str = "key-1";

/// What the next person does at the server, and what it then says of him.
#[derive(Clone)]
pub struct Says {
    pub subject: &'static str,
    /// Whether the account has a passkey.
    pub passkey: bool,
    /// How many seconds ago he last signed in.
    pub ago: i64,
    pub session: &'static str,
    pub lie: Lie,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lie {
    None,
    /// Signed by somebody else, who calls his key the same.
    OtherKey,
    /// "Signed" with the public key as if it were a secret.
    PublicKeyAsSecret,
    Unsigned,
    OtherIssuer,
    OtherAudience,
    MoreAudience,
    OtherNonce,
    NoNonce,
    Expired,
    NoSubject,
    /// Its header says that whoever does not know an extension has to refuse it.
    UnknownExtension,
}

struct Asked {
    nonce: String,
    challenge: String,
    back: String,
}

pub struct Server {
    pub issuer: String,
    pub says: Mutex<Says>,
    key: Ed25519KeyPair,
    codes: Mutex<HashMap<String, Asked>>,
}

fn pkcs8(key: &Ed25519KeyPair) -> EncodingKey {
    EncodingKey::from_ed_der(key.to_pkcs8v1().expect("a key").as_ref())
}

impl Server {
    pub async fn start() -> Arc<Self> {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a port");
        let issuer = format!(
            "http://{}/auth/",
            listener.local_addr().expect("its number")
        );
        let server = Arc::new(Self {
            issuer,
            says: Mutex::new(Says {
                subject: "nobody",
                passkey: true,
                ago: 0,
                session: "s",
                lie: Lie::None,
            }),
            key: Ed25519KeyPair::generate().expect("a key"),
            codes: Mutex::default(),
        });
        let app = Router::new()
            .route("/auth/.well-known/openid-configuration", get(found))
            .route("/auth/keys", get(keys))
            .route("/auth/authorize", get(authorize))
            .route("/auth/token", post(token))
            .with_state(Arc::clone(&server));
        tokio::spawn(async move { axum::serve(listener, app).await });
        server
    }

    pub fn say(&self, change: impl FnOnce(&mut Says)) {
        change(&mut self.says.lock().expect("says"));
    }

    fn public(&self) -> String {
        URL_SAFE_NO_PAD.encode(self.key.public_key().as_ref())
    }

    pub fn sign(&self, lie: Lie, claims: &Value) -> String {
        let mut header = Header::new(Algorithm::EdDSA);
        header.kid = Some(KEY.into());
        if lie == Lie::UnknownExtension {
            header.crit = Some(vec!["not-known".into()]);
        }
        match lie {
            Lie::OtherKey => {
                let other = Ed25519KeyPair::generate().expect("a key");
                jsonwebtoken::encode(&header, claims, &pkcs8(&other)).expect("a token")
            }
            Lie::PublicKeyAsSecret => {
                header.alg = Algorithm::HS256;
                let key = EncodingKey::from_secret(self.key.public_key().as_ref()).expect("a key");
                jsonwebtoken::encode(&header, claims, &key).expect("a token")
            }
            Lie::Unsigned => {
                let part = |v: Value| URL_SAFE_NO_PAD.encode(v.to_string());
                format!(
                    "{}.{}.",
                    part(json!({ "alg": "none", "kid": KEY })),
                    part(claims.clone())
                )
            }
            _ => jsonwebtoken::encode(&header, claims, &pkcs8(&self.key)).expect("a token"),
        }
    }
}

async fn found(State(server): State<Arc<Server>>) -> Json<Value> {
    let at = |name: &str| format!("{}{name}", server.issuer);
    Json(json!({
        "issuer": server.issuer,
        "authorization_endpoint": at("authorize"),
        "token_endpoint": at("token"),
        "jwks_uri": at("keys"),
        "end_session_endpoint": at("logout"),
    }))
}

async fn keys(State(server): State<Arc<Server>>) -> Json<Value> {
    Json(json!({ "keys": [
        { "kty": "AKP", "alg": "ML-DSA-65", "kid": "of a kind to come", "pub": "AA" },
        { "kty": "OKP", "crv": "Ed25519", "alg": "EdDSA", "use": "sig", "kid": KEY, "x": server.public() },
    ] }))
}

/// He is asked nothing: he is whom `Says` names.
async fn authorize(
    State(server): State<Arc<Server>>,
    Query(asked): Query<HashMap<String, String>>,
) -> Response {
    let of = |name: &str| asked.get(name).cloned().unwrap_or_default();
    if of("client_id") != CLIENT
        || of("response_type") != "code"
        || of("code_challenge_method") != "S256"
    {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let code = uuid::Uuid::new_v4().to_string();
    let back = of("redirect_uri");
    let place = format!("{back}?code={code}&state={}", of("state"));
    server.codes.lock().expect("codes").insert(
        code,
        Asked {
            nonce: of("nonce"),
            challenge: of("code_challenge"),
            back,
        },
    );
    Redirect::to(&place).into_response()
}

async fn token(
    State(server): State<Arc<Server>>,
    Form(form): Form<HashMap<String, String>>,
) -> Response {
    let of = |name: &str| form.get(name).cloned().unwrap_or_default();
    let asked = server.codes.lock().expect("codes").remove(&of("code"));
    let Some(asked) = asked else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let verified = URL_SAFE_NO_PAD.encode(Sha256::digest(of("code_verifier"))) == asked.challenge;
    if !verified || of("client_secret") != SECRET || of("redirect_uri") != asked.back {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let says = server.says.lock().expect("says").clone();
    let now = Utc::now().timestamp();
    let mut claims = json!({
        "iss": server.issuer,
        "aud": CLIENT,
        "sub": says.subject,
        "nonce": asked.nonce,
        "iat": now,
        "exp": now + 300,
        "auth_time": now - says.ago,
        "amr": if says.passkey { ["mfa"] } else { ["pwd"] },
        "sid": says.session,
    });
    match says.lie {
        Lie::OtherIssuer => claims["iss"] = json!("https://auth.example.net/"),
        Lie::OtherAudience => claims["aud"] = json!("another"),
        Lie::MoreAudience => claims["aud"] = json!([CLIENT, "another"]),
        Lie::OtherNonce => claims["nonce"] = json!("another"),
        Lie::NoNonce => claims["nonce"] = Value::Null,
        Lie::Expired => claims["exp"] = json!(now - 1),
        Lie::NoSubject => claims["sub"] = Value::Null,
        _ => {}
    }
    Json(json!({ "id_token": server.sign(says.lie, &claims) })).into_response()
}

/// Nobody is asked who he is.
pub fn at_home() -> ironstar_door::Entrance {
    let here = std::net::Ipv4Addr::LOCALHOST.into();
    ironstar_door::Entrance::Local(ironstar_door::Local::at(here).expect("this machine"))
}
