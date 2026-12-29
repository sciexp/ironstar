# ironstar-event-bus

`ironstar-event-bus` tells the open pages of one process that something was committed.
It is the notification half of "notification, then re-read" in [`../README.md`](../README.md); the re-read half is [`ironstar-live`](../ironstar-live/README.md).

Because a page reads the log after every notification, the bus has to guarantee very little, and it does not: a publication is not part of the commit, is not retried, and may be dropped.
The one property it must have is that publishing never waits for a subscriber, since the publisher is the command handler of somebody else's request.
`notices` has that property; a subscriber declared on the Zenoh session directly has it only if it chooses a ring buffer too.

It is built on an in-process [Zenoh](https://zenoh.io) session.
A channel of `tokio` would do the same inside one process; [`../../docs/decisions.md`](../../docs/decisions.md) says why Zenoh is kept.

## What it does

`open_embedded_session` opens a Zenoh session from `zenoh_embedded_config`, which sets no listening endpoint, no endpoint to connect to, and switches multicast and gossip scouting off.

`ZenohEventBus::publish(event)` puts the event, serialized as JSON, on the key `events/{aggregate_type}/{id}`, where the id is what the event's `Identifier` returns.
`publish_events_fire_and_forget` does that for each event of a command; it awaits each publication, and "fire and forget" means that an error is logged and ignored.
`ironstar` calls it after the commit, in `application/give.rs` and `application/runs.rs`.

`ZenohEventBus::notices(kinds)` subscribes to `events/{kind}/**` for each aggregate type named and returns one merged stream of `()`.
The payload and the key are discarded: a subscriber learns that some stream of one of these types changed, and nothing else.
Each subscription uses a ring buffer of one sample, so for each aggregate type at most one notification waits, the last, and a page that does not read holds up nobody.
An empty list of kinds gives a stream that ends at once, and a page that stops after its first look.

`EventBus` is the trait with the one method `publish`, and `ZenohEventBus` is its only implementation.
The trait has no `subscribe`; a subscriber uses `notices`, or `ZenohEventBus::session()` for Zenoh itself.
Zenoh's default handler is a bounded queue that makes the publisher wait when it is full, so whoever subscribes through `session()` passes a `RingChannel`, or a slow reader holds up commands.

## Where it ends

- Nothing is delivered outside the process, and nothing is transactional with the commit. This is not an outbox. A process that stops after the commit and before the publication loses the notification, and no page is open any more to miss it.
- A publication that fails is logged at `warn`, and the pages show the change at their next look, about 15 seconds later at most. No test covers a failed publication.
- Without a bus commands work and every page feed answers 503. `ironstar` runs without one when `IRONSTAR_ENABLE_ZENOH=false`, and also when the session fails to open, which it logs as a warning.
- Not every kind is published. The events of the door (`Account`, `Rights`, `Session`, `Key`) are not, since `ironstar-door` does not depend on this crate, and neither are the `Data` events that publish a dataset version. The end of a request for a bundled dataset is published, under `Ingestion`.
- The id in the key is not always the stream's id. `Catalog` and `QuerySession` events return a constant, so all users publish them on one key each, while their streams are stored per person.
- The whole event is published, although no subscriber in this repository reads a payload, and stream ownership does not exist on the bus. Any code that holds the session can subscribe to `events/**` and receive the events of every principal, and it cannot tell them apart: the owner is in the log's metadata, not in the event. The embedded configuration is the only thing between these events and the network. `ZenohEventBus::new` takes any session, the TCP and TLS transports of Zenoh are compiled in, and this crate adds no authentication or encryption of its own.

## Code that nothing uses

The module `key_expr` describes keys of the form `events/{aggregate_type}/{aggregate_id}/{sequence}` with a sequence number per aggregate, and provides `event_key`, `EventKeyExpr` with a parser, `aggregate_instance_pattern` and `ALL_EVENTS`.
No such sequence exists in the event store, `publish` uses `event_key_without_sequence`, and nothing outside this crate calls any of these items; only `aggregate_type_pattern` is used, by `notices`.
The example in the doc comment of `ZenohEventBus::session` shows a ring buffer of 256; `notices` uses 1.

## Tests

In `src/event_bus.rs`: `publish_and_subscribe_roundtrip`; `key_expression_filtering_works`; `a_page_that_does_not_read_holds_up_nobody`, which publishes 2,000 events to a subscriber that reads nothing and requires the publisher to finish; `zenoh_embedded_config_creates_valid_config`, which checks that a session opens and not that it stays off the network; and `fire_and_forget_logs_errors_but_continues`, which publishes two valid events and asserts nothing.
`src/key_expr.rs` tests its key builders and its parser, and `src/error.rs` has three tests.
None was seen to fail on a planted fault.
