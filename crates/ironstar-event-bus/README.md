# ironstar-event-bus

An open page should show what is new without a reload, so something has to tell it when to look.
After the program has saved an event, it publishes it here, and every open page that follows this kind of event gets a notice.
The program [ironstar](../ironstar/README.md) uses the crate for its lists, such as the to-do list and the runs. The library [Zenoh](https://zenoh.io) carries the messages.

A notice only says that there is something new. The page then reads the log, so it does not become wrong when a notice is lost, late or repeated. For a page that does not take its notices only the last one is kept, so it holds up nobody who saves. The [specification](../../spec/Ironstar/Feed.lean) says this in Lean. The [overview of the crates](../README.md) shows where this one belongs.

## Publishing and following

| What | How |
|------|-----|
| Publish an event | `publish` of `ZenohEventBus`, from the trait `EventBus` |
| Publish several | `publish_events_fire_and_forget`: a failure is logged, and the others are still tried |
| Get notices | `ZenohEventBus::notices`: a stream without content, for the kinds of events that you name |
| Follow by Zenoh's own means | `declare_subscriber` on `ZenohEventBus::session()`, with a `RingChannel`, so that nobody who saves waits for a reader |

The trait `EventBus` can only publish. A subscription of Zenoh ends when its `Subscriber` is dropped, so whoever follows has to hold that value.

Zenoh runs inside the program and does not use the network: `zenoh_embedded_config()` gives it no address to listen at or to connect to.
Sending events to other machines would need another configuration there, and only one program can have the database open.

## Keys

An event is published under a key that names its kind and the thing it is about, such as `events/Todo/abc-123`. Whoever follows names a pattern of keys. `key_expr.rs` makes both:

| Function | Result | For |
|----------|--------|-----|
| `event_key_without_sequence("Todo", "abc-123")` | `events/Todo/abc-123` | The key under which `publish` sends |
| `aggregate_type_pattern("Todo")` | `events/Todo/**` | All events of a kind; `notices` uses it |
| `aggregate_instance_pattern("Todo", "abc-123")` | `events/Todo/abc-123/**` | The events of one thing |
| `ALL_EVENTS` | `events/**` | All events |
| `event_key("Todo", "abc-123", 5)` | `events/Todo/abc-123/5` | One event, by its number; nothing is published so yet |

`EventKeyExpr` takes a key apart into these pieces and puts it together again.

The events themselves are kept by [ironstar-event-store](../ironstar-event-store/README.md).
