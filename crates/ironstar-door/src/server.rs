//! Talking to the sign-in server, by OpenID Connect.
//!
//! Here the server is found, asked, and the signature of what it says is checked. What it
//! says is then judged by `Token::check` and `SignedOut::ends`, and nowhere else.

use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, Utc};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, jwk::Jwk};
use reqwest::Url;
use serde::{Deserialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use tokio::sync::{Mutex, OnceCell, RwLock};

use ironstar_session::{Asked, Purpose, SignedOut, Token, Trusted};

/// Signatures that are made with a secret key and checked with a public one. The others are
/// left out on purpose: with them, a public key could pass for the secret.
const SIGNATURES: [Algorithm; 5] = [
    Algorithm::EdDSA,
    Algorithm::ES256,
    Algorithm::ES384,
    Algorithm::RS256,
    Algorithm::PS256,
];

/// Anybody can send a token with an unknown key, so the server is not asked for its keys
/// more often than this.
const KEYS_AT_MOST_EVERY: Duration = Duration::from_secs(60);

/// The pause after a failed read of the keys: short, because people who sign in during it are refused.
const AFTER_A_FAILURE: Duration = Duration::from_secs(5);

const SIGNED_OUT: &str = "http://schemas.openid.net/event/backchannel-logout";

#[derive(Debug, thiserror::Error)]
pub enum ServerError {
    /// Mostly the certificates of the authorities are missing, as in a container without them.
    #[error(
        "no encrypted connection can be made here: {0}; SSL_CERT_FILE names the file with the certificates of the authorities"
    )]
    NoEncryption(String),
    #[error("the sign-in server cannot be asked: {0}")]
    NotReached(#[from] reqwest::Error),
    #[error("the sign-in server says something else than expected: {0}")]
    Unexpected(String),
    #[error("the signature is not that of the sign-in server: {0}")]
    Signature(String),
}

/// What the server says of itself.
#[derive(Clone, Debug, Deserialize)]
struct Found {
    issuer: String,
    authorization_endpoint: Url,
    token_endpoint: Url,
    jwks_uri: Url,
    end_session_endpoint: Option<Url>,
}

#[derive(Clone, Copy)]
struct NextRead {
    at: Instant,
    failed: bool,
}

pub struct SignInServer {
    trusted: Trusted,
    secret: String,
    provider: Arc<Provider>,
}

/// What a task that reads the keys shares with the requests.
struct Provider {
    issuer: String,
    http: reqwest::Client,
    found: OnceCell<Found>,
    keys: RwLock<Vec<Jwk>>,
    /// Held while the keys are read, so that callers with an unknown key share one request.
    next_read: Arc<Mutex<Option<NextRead>>>,
}

fn with_causes(error: &dyn std::error::Error) -> String {
    let causes = std::iter::successors(Some(error), |e| e.source());
    causes
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(": ")
}

impl SignInServer {
    /// # Errors
    ///
    /// When this machine cannot make encrypted connections.
    pub fn new(trusted: Trusted, secret: String) -> Result<Self, ServerError> {
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(10))
            .build()
            .map_err(|e| ServerError::NoEncryption(with_causes(&e)))?;
        let provider = Provider {
            issuer: trusted.issuer.clone(),
            http,
            found: OnceCell::new(),
            keys: RwLock::default(),
            next_read: Arc::default(),
        };
        Ok(Self {
            trusted,
            secret,
            provider: Arc::new(provider),
        })
    }

    #[must_use]
    pub fn trusted(&self) -> &Trusted {
        &self.trusted
    }

    /// Where the browser is sent.
    ///
    /// # Errors
    ///
    /// When the server cannot be asked.
    pub async fn sign_in_page(&self, asked: &Asked, back: &str) -> Result<Url, ServerError> {
        let mut url = self.provider.found().await?.authorization_endpoint.clone();
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(&asked.verifier));
        {
            let mut query = url.query_pairs_mut();
            query
                .append_pair("response_type", "code")
                .append_pair("client_id", &self.trusted.client)
                .append_pair("redirect_uri", back)
                .append_pair("scope", "openid")
                .append_pair("state", &asked.state)
                .append_pair("nonce", &asked.nonce)
                .append_pair("code_challenge", &challenge)
                .append_pair("code_challenge_method", "S256");
            // Otherwise a session at the server answers, without asking which account it shall be.
            if asked.purpose != Purpose::Enter {
                query
                    .append_pair("prompt", "login")
                    .append_pair("max_age", "0");
            }
        }
        Ok(url)
    }

    /// Where somebody signs out at the server too, if it has such a page.
    pub async fn sign_out_page(&self) -> Option<Url> {
        self.provider
            .found()
            .await
            .ok()?
            .end_session_endpoint
            .clone()
    }

    /// Exchanges the code for what the server says of the person.
    ///
    /// # Errors
    ///
    /// When the server refuses the code, or its signature is not right.
    pub async fn exchange(
        &self,
        code: &str,
        asked: &Asked,
        back: &str,
    ) -> Result<Token, ServerError> {
        let form = [
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", back),
            ("code_verifier", &asked.verifier),
            ("client_id", &self.trusted.client),
            ("client_secret", &self.secret),
        ];
        let place = self.provider.found().await?.token_endpoint.clone();
        let answer = self.provider.http.post(place).form(&form).send().await?;
        if !answer.status().is_success() {
            return Err(ServerError::Unexpected(format!(
                "{} for the authorization code",
                answer.status()
            )));
        }
        #[derive(Deserialize)]
        struct Answer {
            id_token: String,
        }
        let said: Answer = read(answer).await?;
        let claims: Claims = self.checked(&said.id_token).await?;
        Ok(Token {
            issuer: claims.iss,
            audience: claims.aud.into(),
            subject: claims.sub.filter(|sub| !sub.is_empty()).ok_or_else(|| {
                ServerError::Unexpected("it does not say who has signed in".into())
            })?,
            nonce: claims.nonce,
            expires: time(claims.exp)?,
            signed_in_at: claims.auth_time.map(time).transpose()?,
            how: claims.amr,
            session: claims.sid,
        })
    }

    /// Reads the server's message that somebody has signed out there.
    ///
    /// # Errors
    ///
    /// When its signature is not right.
    pub async fn signed_out(&self, token: &str) -> Result<SignedOut, ServerError> {
        let claims: Claims = self.checked(token).await?;
        if time(claims.exp)? <= Utc::now() {
            return Err(ServerError::Unexpected("the message is too old".into()));
        }
        Ok(SignedOut {
            issuer: claims.iss,
            audience: claims.aud.into(),
            subject: claims.sub,
            session: claims.sid,
            nonce: claims.nonce,
            says_so: claims.events.get(SIGNED_OUT).is_some(),
        })
    }

    async fn checked<T: DeserializeOwned + Clone>(&self, token: &str) -> Result<T, ServerError> {
        let wrong = |e: jsonwebtoken::errors::Error| ServerError::Signature(e.to_string());
        let header = jsonwebtoken::decode_header(token).map_err(wrong)?;
        if !SIGNATURES.contains(&header.alg) {
            return Err(ServerError::Signature(format!(
                "{:?} is not accepted",
                header.alg
            )));
        }
        let key = self.key(header.kid.as_deref()).await?;
        let key = DecodingKey::from_jwk(&key).map_err(wrong)?;
        // Only the signature. For whom and until when it holds is judged by our own rules.
        let mut only_signature = Validation::new(header.alg);
        only_signature.validate_exp = false;
        only_signature.validate_aud = false;
        only_signature.required_spec_claims.clear();
        jsonwebtoken::decode(token, &key, &only_signature)
            .map(|data| data.claims)
            .map_err(wrong)
    }

    /// The provider's key with this ID. Providers rotate their keys, so an unknown ID makes us read the JWKS again.
    async fn key(&self, id: Option<&str>) -> Result<Jwk, ServerError> {
        let provider = &self.provider;
        if let Some(key) = named(&provider.keys.read().await, id) {
            return Ok(key);
        }
        let mut next_read = Arc::clone(&provider.next_read).lock_owned().await;
        // Another caller can have read the keys while this one waited.
        if let Some(key) = named(&provider.keys.read().await, id) {
            return Ok(key);
        }
        match *next_read {
            Some(next) if Instant::now() < next.at => {
                if next.failed {
                    return Err(ServerError::Unexpected(
                        "its keys could not be read a few seconds ago".into(),
                    ));
                }
            }
            _ => {
                // A task of its own, because a caller that disconnects drops this future. The read then still
                // finishes, and the pause is recorded.
                let provider = Arc::clone(provider);
                tokio::spawn(async move { provider.renew_keys(&mut next_read).await })
                    .await
                    .map_err(|e| {
                        ServerError::Unexpected(format!("reading its keys failed: {e}"))
                    })??;
            }
        }
        named(&provider.keys.read().await, id)
            .ok_or_else(|| ServerError::Signature("it was made with an unknown key".into()))
    }
}

impl Provider {
    /// Asked when it is first needed, so the program starts also while the server is away.
    async fn found(&self) -> Result<&Found, ServerError> {
        self.found
            .get_or_try_init(|| async {
                let issuer = &self.issuer;
                let place = format!(
                    "{}/.well-known/openid-configuration",
                    issuer.trim_end_matches('/')
                );
                let answer = self.http.get(place).send().await?.error_for_status()?;
                let found: Found = read(answer).await?;
                if found.issuer != *issuer {
                    return Err(ServerError::Unexpected(format!(
                        "it calls itself {}, and the settings say {issuer}",
                        found.issuer
                    )));
                }
                let open = [
                    Some(&found.authorization_endpoint),
                    Some(&found.token_endpoint),
                    Some(&found.jwks_uri),
                    found.end_session_endpoint.as_ref(),
                ]
                .into_iter()
                .flatten()
                .any(|url| url.scheme() != "https");
                if open && issuer.starts_with("https:") {
                    return Err(ServerError::Unexpected(
                        "it names an address without encryption".into(),
                    ));
                }
                Ok(found)
            })
            .await
    }

    async fn read_keys(&self) -> Result<Vec<Jwk>, ServerError> {
        #[derive(Deserialize)]
        struct Answer {
            keys: Vec<serde_json::Value>,
        }
        let place = self.found().await?.jwks_uri.clone();
        let answer = self.http.get(place).send().await?.error_for_status()?;
        let answer: Answer = read(answer).await?;
        // A server can have keys of a kind that we do not know, beside those we do.
        let keys = answer.keys.into_iter();
        Ok(keys
            .filter_map(|key| serde_json::from_value(key).ok())
            .collect())
    }

    /// Reads the keys and records when they may be read next.
    async fn renew_keys(&self, next_read: &mut Option<NextRead>) -> Result<(), ServerError> {
        let read = self.read_keys().await;
        let pause = if read.is_ok() {
            KEYS_AT_MOST_EVERY
        } else {
            AFTER_A_FAILURE
        };
        // Counted from the end of the request, which itself can take longer than the pause.
        *next_read = Some(NextRead {
            at: Instant::now() + pause,
            failed: read.is_err(),
        });
        *self.keys.write().await = read?;
        Ok(())
    }
}

/// A token that does not name its key is accepted only when there is no choice.
fn named(keys: &[Jwk], name: Option<&str>) -> Option<Jwk> {
    match (name, keys) {
        (Some(_), _) => keys
            .iter()
            .find(|key| key.common.key_id.as_deref() == name)
            .cloned(),
        (None, [only]) => Some(only.clone()),
        (None, _) => None,
    }
}

async fn read<T: DeserializeOwned>(answer: reqwest::Response) -> Result<T, ServerError> {
    let bytes = answer.bytes().await?;
    serde_json::from_slice(&bytes).map_err(|e| ServerError::Unexpected(e.to_string()))
}

fn time(seconds: i64) -> Result<DateTime<Utc>, ServerError> {
    DateTime::from_timestamp(seconds, 0)
        .ok_or_else(|| ServerError::Unexpected(format!("{seconds} is not a valid time")))
}

#[derive(Clone, Deserialize)]
struct Claims {
    iss: String,
    aud: Audience,
    sub: Option<String>,
    exp: i64,
    nonce: Option<String>,
    auth_time: Option<i64>,
    #[serde(default)]
    amr: Vec<String>,
    sid: Option<String>,
    #[serde(default)]
    events: serde_json::Value,
}

#[derive(Clone, Deserialize)]
#[serde(untagged)]
enum Audience {
    One(String),
    Many(Vec<String>),
}

impl From<Audience> for Vec<String> {
    fn from(audience: Audience) -> Self {
        match audience {
            Audience::One(one) => vec![one],
            Audience::Many(many) => many,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use axum::Json;
    use axum::http::StatusCode;
    use axum::routing::get;

    use super::*;

    /// A provider whose JWKS takes `slow` to answer and then has `keys`, or fails without them.
    async fn provider(
        slow: Duration,
        keys: Option<serde_json::Value>,
    ) -> (SignInServer, Arc<AtomicUsize>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let issuer = format!("http://{}", listener.local_addr().unwrap());
        let found = serde_json::json!({
            "issuer": issuer,
            "authorization_endpoint": format!("{issuer}/authorize"),
            "token_endpoint": format!("{issuer}/token"),
            "jwks_uri": format!("{issuer}/keys"),
        });
        let requests = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&requests);
        let jwks = move || async move {
            counted.fetch_add(1, Ordering::SeqCst);
            tokio::time::sleep(slow).await;
            keys.map(|keys| Json(serde_json::json!({ "keys": keys })))
                .ok_or(StatusCode::SERVICE_UNAVAILABLE)
        };
        let routes = axum::Router::new()
            .route(
                "/.well-known/openid-configuration",
                get(|| async { Json(found) }),
            )
            .route("/keys", get(jwks));
        tokio::spawn(async move { axum::serve(listener, routes).await });
        let trusted = Trusted {
            issuer,
            client: "test".into(),
        };
        (SignInServer::new(trusted, String::new()).unwrap(), requests)
    }

    fn rsa_key(id: &str) -> serde_json::Value {
        serde_json::json!({ "kty": "RSA", "kid": id, "n": "AQAB", "e": "AQAB" })
    }

    #[tokio::test]
    async fn a_failed_read_of_the_keys_is_not_repeated_for_every_token() {
        let (server, requests) = provider(Duration::from_millis(50), None).await;
        let (one, other) = tokio::join!(server.key(Some("forged-1")), server.key(Some("forged-2")));
        assert!(one.is_err() && other.is_err());
        assert!(server.key(Some("forged-3")).await.is_err());
        assert_eq!(requests.load(Ordering::SeqCst), 1);

        server.provider.next_read.lock().await.as_mut().unwrap().at = Instant::now();
        assert!(server.key(Some("forged-4")).await.is_err());
        assert_eq!(
            requests.load(Ordering::SeqCst),
            2,
            "read again after the pause"
        );
    }

    #[tokio::test]
    async fn a_known_key_does_not_wait_while_the_keys_are_read() {
        let keys = serde_json::json!([rsa_key("known")]);
        let (server, requests) = provider(Duration::ZERO, Some(keys)).await;
        assert!(server.key(Some("known")).await.is_ok());
        assert!(server.key(Some("forged")).await.is_err());
        assert_eq!(requests.load(Ordering::SeqCst), 1);

        let _reading = server.provider.next_read.lock().await;
        let known = tokio::time::timeout(Duration::from_secs(5), server.key(Some("known"))).await;
        assert!(matches!(known, Ok(Ok(_))), "it waited for the read");
    }

    #[tokio::test]
    async fn a_caller_that_disconnects_does_not_cancel_the_read() {
        let slow = Duration::from_millis(200);
        let soon = Duration::from_millis(50);
        let keys = serde_json::json!([rsa_key("known")]);
        let (server, requests) = provider(slow, Some(keys)).await;
        let dropped = tokio::time::timeout(soon, server.key(Some("forged"))).await;
        assert!(dropped.is_err(), "the read was still in progress");
        assert!(server.key(Some("known")).await.is_ok());
        assert_eq!(requests.load(Ordering::SeqCst), 1);

        let (server, requests) = provider(slow, None).await;
        let dropped = tokio::time::timeout(soon, server.key(Some("forged-1"))).await;
        assert!(dropped.is_err(), "the read was still in progress");
        assert!(server.key(Some("forged-2")).await.is_err());
        assert_eq!(requests.load(Ordering::SeqCst), 1);
    }
}
