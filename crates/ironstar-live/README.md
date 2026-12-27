# ironstar-live

An open page should show what is new without a reload, and it should not become wrong when a message is lost.
This crate looks into the log for such a page: at once, after each notice and after 15 quiet seconds. It sends what is new.
You need it when you write a page that updates itself, as [ironstar](../ironstar/README.md) does for the to-do list and the runs.

What the page gets is always built from the log, as `Page.look` in [Feed.lean](../../spec/Ironstar/Feed.lean) says. A notice only says *when* to look, so it may come twice, late or not at all. The [overview of the crates](../README.md) shows where this one belongs.

| Name | What it does |
|---|---|
| `feed` | Gives a guest the stream of a page, and asks before anything is sent whether he may still see it |
| `follow` | The same without a guest. It sends a comment every 15 seconds to keep a quiet connection open. When the log cannot be read, the stream breaks and the browser comes back |
| `patch`, `patch_at` | Make the event with which Datastar replaces the piece of the page that has the same id. `patch_at` adds the place in the log |
| `DatastarRequest` | Tells whether Datastar sent the request from an open page |

A program gives the notices, any stream of them. In ironstar they come from [ironstar-event-bus](../ironstar-event-bus/README.md). It must listen before it calls `feed`: what is written between then and the first look comes with that look, and its notice finds nothing new.

```rust
let notices = bus.notices(&["Todo"]).await?;
ironstar_live::feed(guest, notices, NOTHING_SENT, move |known| list_since(log.clone(), known)).await
```

Whether a guest may still see the page is asked of [ironstar-door](../ironstar-door/README.md).
