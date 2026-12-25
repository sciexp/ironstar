//! The stream of an open page, as `Page.look` in `spec/Ironstar/Feed.lean` says: whatever a
//! notice says, the page is built from the log. So a notice may come twice, late or not at
//! all, and a page that comes back after a lost connection is right with its first look.

use std::future::Future;
use std::io;
use std::time::Duration;

use axum::response::sse::{Event, KeepAlive, Sse};
use futures::stream::{self, Stream, StreamExt};
use tokio::time::timeout;
use zenoh::handlers::FifoChannelHandler;
use zenoh::pubsub::Subscriber;
use zenoh::sample::Sample;

/// Proxies close a connection on which nothing comes for 30 to 60 seconds. After as long
/// without a notice the page looks too, in case one was lost.
const KEEP_ALIVE: Duration = Duration::from_secs(15);

/// What several subscribers hear, as notices without content.
pub fn notices(
    subscribers: Vec<Subscriber<FifoChannelHandler<Sample>>>,
) -> impl Stream<Item = ()> + Send + Unpin {
    stream::select_all(subscribers.into_iter().map(|subscriber| {
        Box::pin(stream::unfold(subscriber, |subscriber| async move {
            subscriber.recv_async().await.ok().map(|_| ((), subscriber))
        }))
    }))
}

/// Looks at once, after each notice, and when it has been quiet for a while. `look` is given the place in the log up to
/// which the page knows it, and says the new place and what to send.
///
/// The page must listen before this is called. What is written between then and the first
/// look comes with that look, and its notice then finds nothing new.
///
/// # Errors
///
/// When the first look fails. When a later one does, the connection breaks, and the page asks
/// again. It would not after an end without an error: it would take that for the last word.
pub async fn follow<N, L, F, W>(
    notices: N,
    known: i64,
    look: L,
) -> Result<Sse<impl Stream<Item = Result<Event, io::Error>> + Send + use<N, L, F, W>>, W>
where
    N: Stream<Item = ()> + Send + Unpin + 'static,
    L: Fn(i64) -> F + Send + 'static,
    F: Future<Output = Result<(i64, Vec<Event>), W>> + Send + 'static,
    W: std::fmt::Display + Send + 'static,
{
    let (known, first) = look(known).await?;
    // Many notices that wait together are answered by one look.
    let notices = notices.ready_chunks(256);
    let later = stream::unfold(Some((notices, look, known)), |state| async move {
        let (mut notices, look, known) = state?;
        if let Ok(None) = timeout(KEEP_ALIVE, notices.next()).await {
            return None;
        }
        match look(known).await {
            Ok((known, events)) => Some((Ok(events), Some((notices, look, known)))),
            Err(e) => {
                tracing::warn!(error = %e, "Could not look into the log for a page");
                Some((Err(io::Error::other(e.to_string())), None))
            }
        }
    });
    let events = stream::once(async move { Ok(first) })
        .chain(later)
        .flat_map(|events: io::Result<Vec<Event>>| {
            let (events, error) = match events {
                Ok(events) => (events, None),
                Err(e) => (Vec::new(), Some(Err(e))),
            };
            stream::iter(events.into_iter().map(Ok).chain(error))
        });
    let keep_alive = KeepAlive::new().interval(KEEP_ALIVE).text("keepalive");
    Ok(Sse::new(events).keep_alive(keep_alive))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::BodyDataStream;
    use axum::response::IntoResponse;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicI64, Ordering};

    async fn next(body: &mut BodyDataStream) -> Option<String> {
        let chunk = body.next().await?.unwrap();
        Some(String::from_utf8(chunk.to_vec()).unwrap())
    }

    /// The clock stands still while something is to be done, and jumps to the next moment
    /// that somebody waits for, so 15 seconds pass at once.
    #[tokio::test(start_paused = true)]
    async fn a_quiet_page_is_kept_open_and_breaks_when_the_log_cannot_be_read() {
        let (tell, notices) = futures::channel::mpsc::unbounded();
        let log = Arc::new(AtomicI64::new(1));
        let read = Arc::clone(&log);
        let page = follow(notices, 0, move |known| {
            let now = read.load(Ordering::SeqCst);
            async move {
                match now {
                    -1 => Err("the log cannot be read"),
                    now if now == known => Ok((known, vec![])),
                    now => Ok((now, vec![Event::default().data(now.to_string())])),
                }
            }
        })
        .await
        .unwrap();
        let mut body = page.into_response().into_body().into_data_stream();
        assert_eq!(next(&mut body).await.unwrap(), "data: 1\n\n");

        let began = tokio::time::Instant::now();
        assert_eq!(next(&mut body).await.unwrap(), ": keepalive\n\n");
        assert_eq!(began.elapsed().as_secs(), KEEP_ALIVE.as_secs());

        // A notice that says nothing new, and one that does.
        tell.unbounded_send(()).unwrap();
        log.store(2, Ordering::SeqCst);
        tell.unbounded_send(()).unwrap();
        assert_eq!(next(&mut body).await.unwrap(), "data: 2\n\n");

        // A notice that was lost.
        log.store(3, Ordering::SeqCst);
        assert_eq!(next(&mut body).await.unwrap(), "data: 3\n\n");

        log.store(-1, Ordering::SeqCst);
        tell.unbounded_send(()).unwrap();
        assert!(body.next().await.unwrap().is_err());
    }
}
