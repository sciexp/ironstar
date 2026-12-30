# ironstar-telemetry

`ironstar-telemetry` sends measurements and spans of a program to an [OpenTelemetry](https://opentelemetry.io) collector.
Nothing is sent unless `OTEL_EXPORTER_OTLP_ENDPOINT` names one.
It is a crate of its own so that every program built from these crates reports its requests in the same form, and one dashboard and one set of alerts can read them all.

## What a program does with it

```rust
let telemetry = Telemetry::start("my-program", env!("CARGO_PKG_VERSION"))?;   // None without a collector
let pages = pages.layer(axum::middleware::from_fn(measure));                  // around all routes
// ... serve ...
if let Some(telemetry) = telemetry {
    let _ = tokio::task::spawn_blocking(move || telemetry.stop()).await;      // it waits for its own threads
}
```

- `Telemetry::start` takes the name and the version of the service. `OTEL_SERVICE_NAME` wins over the name.
- `measure` records `http.server.request.duration` in seconds, with `http.request.method`, `http.route` and `http.response.status_code`. The time ends when the answer begins, so an open event stream does not count as a long request.
- `Telemetry::layer` is for `tracing_subscriber` and hands on the spans of the crates whose names begin with that of the program. A program that does not take it sends no spans.
- `LIMITS` are the bounds of the histogram's groups, for a measurement of the program's own that is also in seconds.

Other measurements that a crate makes through `opentelemetry::global` are sent too, such as `ironstar.events` of [`ironstar-event-store`](../ironstar-event-store/README.md).

## What is never sent

A route is named as the program names it, `/todos/api/{id}`, and never as it was asked for; a request without a route is `none`.
A method that is not in `known_method` is `_OTHER`, because anybody can make one up and each would be a series of its own.
Messages and the spans of libraries stay out, since they can repeat what somebody sent.
The test `the_collector_learns_nothing_that_people_wrote` in [`ironstar`](../ironstar/README.md) runs the program against a made-up collector and looks for what it wrote.
