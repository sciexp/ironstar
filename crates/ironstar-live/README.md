---
title: ironstar-live
---

# ironstar-live

The stream of an open page. It does what `Page.look` in [Feed.lean](../../spec/Ironstar/Feed.lean) says: at every look, what the page gets is built from the log. A notice only says *when* to look. So a page does not become wrong when a notice comes twice, late or not at all, or when the connection is lost.

| | |
|---|---|
| `feed` | Looks at once and after each notice, and asks before anything is sent whether the guest may still see it |
| `follow` | The same without a guest. It keeps a quiet connection open with a comment every 15 seconds. When the log cannot be read, the stream breaks and the browser comes back |
| `patch`, `patch_at` | Make the event with which Datastar replaces the piece of the page that has the same id. `patch_at` adds the place in the log |
| `DatastarRequest` | Tells whether Datastar sent the request from an open page |

A program gives the notices, any stream of them. In ironstar they come from [ironstar-event-bus](../ironstar-event-bus/README.md). It must listen before it calls `feed`: what is written between then and the first look comes with that look, and its notice finds nothing new.

```rust
let bus = state.event_bus.notices(&["Todo"]).await?;
ironstar_live::feed(guest, bus, NOTHING_SENT, move |known| list_since(log.clone(), known)).await
```

Who may still see it is asked of [ironstar-door](../ironstar-door/README.md).
