//! Talking to the sign-in server, by OpenID Connect.
//!
//! Here the server is found, asked, and the signature of what it says is checked. What it
//! says is then judged by `Token::check` and `SignedOut::ends`, and nowhere else.

use std::time::{Duration, Instant};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, Utc};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, jwk::Jwk};
use reqwest::Url;
use serde::{Deserialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use tokio::sync::{Mutex, OnceCell};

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

#[derive(Default)]
struct Keys {
    keys: Vec<Jwk>,
    asked: Option<Instant>,
}

pub struct SignInServer {
    trusted: Trusted,
    secret: String,
    http: reqwest::Client,
    found: OnceCell<Found>,
    keys: Mutex<Keys>,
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
        Ok(Self {
            trusted,
            secret,
            http,
            found: OnceCell::new(),
            keys: Mutex::default(),
        })
    }

    #[must_use]
    pub fn trusted(&self) -> &Trusted {
        &self.trusted
    }

    /// Asked when it is first needed, so the program starts also while the server is away.
    async fn found(&self) -> Result<&Found, ServerError> {
        self.found
            .get_or_try_init(|| async {
                let issuer = &self.trusted.issuer;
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

    /// Where the browser is sent.
    ///
    /// # Errors
    ///
    /// When the server cannot be asked.
    pub async fn sign_in_page(&self, asked: &Asked, back: &str) -> Result<Url, ServerError> {
        let mut url = self.found().await?.authorization_endpoint.clone();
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
        self.found().await.ok()?.end_session_endpoint.clone()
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
        let place = self.found().await?.token_endpoint.clone();
        let answer = self.http.post(place).form(&form).send().await?;
        if !answer.status().is_success() {
            return Err(ServerError::Unexpected(format!(
                "{} for the code",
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

    /// The server's key of this name. It changes them now and then, so an unknown name makes
    /// us ask again.
    async fn key(&self, name: Option<&str>) -> Result<Jwk, ServerError> {
        let mut known = self.keys.lock().await;
        if let Some(key) = named(&known.keys, name) {
            return Ok(key);
        }
        if known
            .asked
            .is_none_or(|asked| asked.elapsed() >= KEYS_AT_MOST_EVERY)
        {
            #[derive(Deserialize)]
            struct Answer {
                keys: Vec<serde_json::Value>,
            }
            let place = self.found().await?.jwks_uri.clone();
            let answer = self.http.get(place).send().await?.error_for_status()?;
            let answer: Answer = read(answer).await?;
            // A server can have keys of a kind that we do not know, beside those we do.
            known.keys = answer
                .keys
                .into_iter()
                .filter_map(|key| serde_json::from_value(key).ok())
                .collect();
            known.asked = Some(Instant::now());
        }
        named(&known.keys, name)
            .ok_or_else(|| ServerError::Signature("it was made with an unknown key".into()))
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
        .ok_or_else(|| ServerError::Unexpected(format!("{seconds} is no time")))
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
