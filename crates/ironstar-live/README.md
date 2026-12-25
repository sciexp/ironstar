---
title: ironstar-live
---

# ironstar-live

The stream of an open page. It does what `Page.look` in [Feed.lean](../../spec/Ironstar/Feed.lean) says: what a page gets is built from the log at every look, and a notice only says *when* to look. So a notice that comes twice, late or not at all makes no page wrong, and neither does a lost connection.

| | |
|---|---|
| `feed` | Looks at once and after each notice, and asks before anything is sent whether the guest may still see it |
| `follow` | The same without a guest. It keeps a quiet connection open with a comment every 15 seconds. When the log cannot be read, the stream breaks and the browser comes back |
| `patch`, `patch_at` | Make of a piece of the page what Datastar puts in the place of the one with its id, the second with the place in the log |
| `DatastarRequest` | Tells what a page asks for by itself from a browser that wants to see a page |

A program gives the notices, any stream of them. In ironstar they come from [ironstar-event-bus](../ironstar-event-bus/README.md). It must listen before it calls `feed`: what is written between then and the first look comes with that look, and its notice finds nothing new.

```rust
let bus = state.event_bus.notices(&["Todo"]).await?;
ironstar_live::feed(guest, bus, NOTHING_SENT, move |known| list_since(log.clone(), known)).await
```

Who may still see it is asked of [ironstar-door](../ironstar-door/README.md).
