# ironstar-live

`ironstar-live` is the server-sent event stream of one open page.
It implements the pattern "notification, then re-read" of [`../README.md`](../README.md): the stream is never given a change to forward, only a signal that there is something new, and it then calls a function of the page that reads the log.
A notification that is lost, late or repeated can therefore make a page late and not wrong.

The second thing it does is the reason it depends on [`ironstar-door`](../ironstar-door/README.md): a stream can stay open for hours and outlive the session or the API key it was opened with, so the principal is checked again after every read and before its result is passed on.

## API

```rust
// follow.rs; the bounds are shortened
pub async fn follow<N, L, F, W>(notices: N, known: i64, look: L) -> Result<Sse<...>, W>
where
    N: Stream<Item = ()> + Send + Unpin + 'static,
    L: Fn(i64) -> F + Send + 'static,
    F: Future<Output = Result<(i64, Vec<Event>), W>> + Send + 'static,
    W: Display + Send + 'static,

// lib.rs; the same bounds, with E: std::error::Error in the place of W
pub async fn feed<N, L, F, E>(principal: Principal, notices: N, known: i64, look: L)
    -> Result<Sse<...>, NoMore<E>>
```

`look` is the page's read function.
It is given `known`, the global position in the log up to which the page has been sent, and returns the new position and the SSE events to send, or an empty list when nothing is new.
`notices` is any stream of `()`; in `ironstar` it is `ZenohEventBus::notices` of [`ironstar-event-bus`](../ironstar-event-bus/README.md).

`follow` looks once before it answers, so the first events are the page's present state and an error of the first look becomes the handler's error, with a status the handler chooses.
`ironstar` answers 500 to every such error, also to a principal who is already gone.
After that it looks when a notification arrives and when none arrived for 15 seconds (`KEEP_ALIVE`).
Notifications that are waiting together, up to 256, are answered by one look.
A keep-alive comment is sent after 15 seconds in which no event was sent, because proxies close a connection that is silent for 30 to 60 seconds.

`feed` is `follow` with each look wrapped in `Principal::still`: the look runs, then the door is asked whether the principal may still be here, and only then is the result sent.
Once the session has ended, the key has been revoked, or the right to use the program has been taken, the result is dropped and the stream ends with an error; a database error during that check counts the same and is reported as `NoMore::Gone`.
Keep-alive comments are outside the check.
The first look is wrapped too, so a principal that is gone gets `NoMore::Gone` and no stream.

`patch(piece)` turns a rendered piece of HTML into a Datastar `datastar-patch-elements` event, which Datastar morphs into the element with the same `id`.
`patch_at(piece, place)` also sets the SSE event id to the log position when `place` is greater than 0. Datastar sends that id back as `Last-Event-ID` when it retries the same request, and a page that is loaded again starts without it; whether a feed reads the header is the feed's affair.
`NOTHING_SENT`, -1, is the `known` to start with so that an empty log still sends an empty list.
`DatastarRequest` is an extractor that says whether a request carries `datastar-request: true`, that is whether Datastar sent it from an open page. Nothing outside this crate uses it; the door tests for the header itself.

A feed handler after the one for the to-do list in `ironstar`, which goes through a helper that also answers 503 when there is no bus, and what its page needs:

```rust
async fn feed_handler(principal: Principal, Mine(state): Mine<TodoAppState>)
    -> Result<impl IntoResponse, StatusCode>
{
    let repo = state.repo;                                    // scoped to the principal by Mine
    let notices = state.bus.notices(&["Todo"]).await          // subscribe first
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    feed(principal, notices, NOTHING_SENT, move |known| list_since(Arc::clone(&repo), known))
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}
// list_since reads the events, returns (known, vec![]) when the last position is known,
// and otherwise (latest, vec![patch_at(the rendered list, latest)]).
```

The route is an entry of the `List` like any other.
The page opens it with Datastar, in `ironstar` by `"data-init"=(keep("/todos/api/feed"))`, and every element a patch replaces must be in the first rendering of the page with its `id`.

## Caller requirements

- **Subscribe before calling.** The notification stream must already be listening when `follow` is called; what is written between the subscription and the first look is then found by that look, and its notification finds nothing new. The signature enforces only that a stream is passed, not when it was made.
- **`look` must only read.** In `feed` it runs before the principal is checked, and its result may be thrown away.
- **`look` must scope what it reads to the principal.** `feed` checks that the principal is still valid, not what the function returns; ownership comes from the repository the handler got through `Mine<T>`.
- **Return nothing when nothing is new**, by comparing the position; otherwise every notification and every 15 seconds resends the page.

## Limitations

- After the principal is gone no result of a read is passed on. The connection is closed by the next look, which starts at the next notification or 15 seconds after the wait began, and takes the time of the read and of the check. The stream advances only while the client reads, so a client that stops reading keeps its connection until the transport ends it.
- A later look that fails ends the stream with an I/O error, on purpose: the comment on `follow` says that the page then asks again, and would take an end without an error for the last word. If the notification stream itself ends, `follow` does end without an error, and with Datastar's defaults the page stops updating. The pages of `ironstar` ask again after either end (`keep` in its `presentation/layout.rs`).
- Each look of `feed` costs the guard's check. For a session that is the row, the `Session` stream, the person's `Rights` stream, and the `Account` stream of the administrator if the settings name one; for a key, the `Key` stream and the latter two. Without sign-in nothing is read. With many open pages that is that many reads every 15 seconds even when nothing happens. This was not measured.
- `follow` needs nothing from the door, and the crate depends on it all the same; a program that wants only `follow` compiles `ironstar-door` and what it brings.
- What a person sees after sign-out is not decided here. The stream breaks with an error, Datastar asks again, and the guard answers that request 401. With Datastar's defaults that is the last request; with `retry: 'always'` it would go on, so the error banner of `ironstar` ends it.
- With Datastar's defaults a page asks at most ten times over the life of its stream, however often it has connected in between, and not at all after a status such as 502. The first look is followed by the line `retry: 1000`, which sets the growing wait between two attempts back to one second.
- An open stream does not end when the program is asked to stop. `ironstar` breaks its streams itself at shutdown (`end_with` in its `main.rs`); a program with graceful shutdown has to do the same.

## Tests

`a_quiet_page_is_kept_open_and_breaks_when_the_log_cannot_be_read` in `src/follow.rs` drives `follow` with a channel and a paused clock: the first look, the keep-alive after 15 seconds, a notification with nothing new, a lost notification, and a failing read.
`only_true_means_true` in `src/asked.rs` tests `DatastarRequest`.
`feed` has no test in this crate.
It is exercised through `ironstar`, in `tests/all/sign_in.rs` (`an_open_page_gets_nothing_more_after_he_has_signed_out`, `an_open_page_shows_only_what_is_his_and_only_while_he_may`) and `tests/all/feeds.rs` (`after_a_lost_connection_the_list_is_whole`, `an_event_between_listening_and_reading_counts_once`).
None of these was seen to fail on a planted fault.

Adding a live page to `ironstar` is step 5 of [a new aggregate with a page](../README.md#a-new-aggregate-with-a-page).
