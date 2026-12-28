//! The idempotency key of a command, from the request that brings it.

use axum::body::{Body, to_bytes};
use axum::extract::{FromRequest, Request};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use ironstar_event_store::Sent;
use sha2::{Digest, Sha256};
use uuid::Uuid;

/// The header in which a command brings its idempotency key.
pub const IDEMPOTENCY_KEY: &str = "idempotency-key";

/// A request with a key is read whole before the rest of it is looked at; none may be longer.
const LONGEST: usize = 2 << 20;

/// What a command brings in its request, and beside it the idempotency key of the request with
/// its checksum, if it has a key.
///
/// The checksum is taken over the method, the path with its query, and the body, as they came:
/// the same key stands for the same request, and not for a command, into which the handler may
/// put an id that it makes.
///
/// The key goes to [`crate::application::given`] with the one command that the handler gives.
/// A handler that first gives a command of its own, which begins what the request needs, hands
/// the key with the last; one that gives a command for each of several things takes none. A
/// command without a body takes its request as [`axum::body::Bytes`].
pub struct Once<T>(pub Option<Sent>, pub T);

impl<S, T> FromRequest<S> for Once<T>
where
    S: Send + Sync,
    T: FromRequest<S>,
{
    type Rejection = Response;

    async fn from_request(request: Request, state: &S) -> Result<Self, Response> {
        let Some(key) = request.headers().get(IDEMPOTENCY_KEY).cloned() else {
            let rest = T::from_request(request, state).await;
            return rest
                .map(|rest| Self(None, rest))
                .map_err(IntoResponse::into_response);
        };
        let (parts, body) = request.into_parts();
        let body = to_bytes(body, LONGEST)
            .await
            .map_err(|_| StatusCode::PAYLOAD_TOO_LARGE.into_response())?;
        let mut hash = Sha256::new();
        hash.update(parts.method.as_str());
        hash.update(b"\n");
        hash.update(parts.uri.path_and_query().map_or("", |path| path.as_str()));
        hash.update(b"\n");
        hash.update(&body);
        let checksum: String = hash
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let sent = key.to_str().ok().and_then(|key| Sent::new(key, checksum));
        let Some(sent) = sent else {
            let longest = Sent::LONGEST;
            let why = format!("Idempotency-Key takes 1 to {longest} visible ASCII characters");
            return Err((StatusCode::BAD_REQUEST, why).into_response());
        };
        let request = Request::from_parts(parts, Body::from(body));
        let rest = T::from_request(request, state).await;
        rest.map(|rest| Self(Some(sent), rest))
            .map_err(IntoResponse::into_response)
    }
}

/// What a form of a page needs so that its command is stored once, however often it goes out.
///
/// The server makes an id when it renders the form, so each form in each window has its own,
/// and the page counts beside it. A request goes out under `<id>/<count>`. The page counts up
/// when it has heard what became of the command: that it was stored, or that it was refused.
/// While it has heard nothing, the same key goes out again, with the repetitions that Datastar
/// sends by itself and with the next press.
pub struct Keyed {
    id: Uuid,
    count: &'static str,
}

impl Keyed {
    /// `count` names the signal that counts. It begins with `_`, so that it is not sent.
    #[must_use]
    pub fn new(count: &'static str) -> Self {
        let id = Uuid::new_v4();
        Self { id, count }
    }

    /// For `data-signals` of the form.
    #[must_use]
    pub fn signal(&self) -> String {
        format!("{}: 0", self.count)
    }

    /// For the options of the request. Datastar reads them once, when the request is made, and
    /// sends its repetitions with the same headers.
    #[must_use]
    pub fn header(&self) -> String {
        let Self { id, count } = self;
        format!("headers: {{'Idempotency-Key': '{id}/' + ${count}}}")
    }

    /// For `data-on:datastar-fetch` of the form. `$_refused` is set by the notice of the page,
    /// also when the server did not answer or answered with an error of its own; then the
    /// outcome is not known, and the count stays.
    #[must_use]
    pub fn heard(&self) -> String {
        let count = self.count;
        format!(
            "evt.detail.el === el && (evt.detail.type === 'finished' ? !$_refused \
             : evt.detail.type === 'error' && evt.detail.argsRaw.status < '500') && ${count}++"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::Keyed;

    #[test]
    fn each_form_has_a_key_of_its_own() {
        assert_ne!(Keyed::new("_n").header(), Keyed::new("_n").header());
    }
}
