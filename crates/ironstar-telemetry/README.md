# ironstar-telemetry

`ironstar-telemetry` sends measurements and spans of a program to an [OpenTelemetry](https://opentelemetry.io) collector.
Nothing is sent unless `OTEL_EXPORTER_OTLP_ENDPOINT` names one.
It is a crate of its own so that every program built from these crates reports its requests in the same form, and one dashboard and one set of alerts can read them all.

## Usage

```rust
let telemetry = Telemetry::start("my-program", env!("CARGO_PKG_VERSION"))?;   // None without a collector
let pages = pages.layer(axum::middleware::from_fn(measure));                  // around all routes
// ... serve ...
if let Some(telemetry) = telemetry {
    let _ = tokio::task::spawn_blocking(move || telemetry.stop()).await;      // it waits for its own threads
}
```

- `Telemetry::start` takes the name and the version of the service. `OTEL_SERVICE_NAME` wins over the name.
- `measure` records `http.server.request.duration` in seconds, with `http.request.method`, `http.route` and `http.response.status_code`, and makes one span for the request. Both end when the answer begins, so an open event stream does not count as a long request. It also gives the request a name and sends it back in the header `x-request-id`.
- `tell` is for what only the program knows of a request: `tell::refused`, `tell::failed`, `tell::kind`, `tell::repeated`, `tell::wrote` and `tell::nothing_came`. `tell::request_id` gives the name, for the number that a person is shown with an error.
- `Telemetry::layer` is for `tracing_subscriber` and hands on the spans of the crates whose names begin with that of the program or with `ironstar`. A program that does not take it sends no spans. A filter for the log belongs on the layer of the log, `fmt::layer().with_filter(…)`, because one before all layers ends the spans too.
- `LIMITS` are the bounds of the histogram's groups, for a measurement of the program's own that is also in seconds.

Other measurements that a crate makes through `opentelemetry::global` are sent too, such as `ironstar.events` of [`ironstar-event-store`](../ironstar-event-store/README.md).

## The span of a request

One span holds everything about a request, so that a question nobody has thought of yet can be asked of the spans that are there already.

| Field | What it says |
| --- | --- |
| the name of the span | method and route: `GET /todos/api/{id}` |
| `http.request.method`, `http.route`, `http.response.status_code` | as OpenTelemetry defines them |
| the status of the span | error when the program failed; a refusal is none |
| `error.type` | the word for the failure, or the number of the status if the program told none |
| `request_id` | the name of the request, also in the answer's header and on each line of the log |
| `app.answer.stream` | whether the answer is an event stream |
| `app.requests.open` | how many requests were being answered, with this one |
| `app.way` | how whoever asked was let in: `page`, `key` or `local`; from `ironstar-door` |
| `app.command` | the command's name in the program's list; from `ironstar-door` |
| `app.command.kind` | which command the body held, where one route takes several |
| `app.outcome` | `done`, `repeated`, `refused`, `failed`, or `nothing` when whoever asked has waited in vain |
| `app.refused.by` | the word for the rule that refused |
| `app.events.written` | how many events went into the log |

Below it stands a span `query` for each SQL query, with `app.query`, a word for which query it was, and `rows` and `succeeded`; `ironstar-analytics-infra` makes it.

A span without `app.outcome` and without a status is a request whose asker had gone before the answer began.
What happens after the answer has begun is not in the span, such as an event stream that breaks off.

## What is never sent

A route is named as the program names it, `/todos/api/{id}`, and never as it was asked for; a request without a route is `none`.
A method that is not in `known_method` is `_OTHER`, because anybody can make one up and each would be a series of its own.
The functions of `tell` take only `&'static str`, a word that stands in the program's own code, and numbers. A text that was made while the program runs does not compile there. It can still be leaked into one on purpose, which nothing prevents.
Messages and the spans of libraries stay out, since they can repeat what somebody sent. The program's own log has the messages, under the same `request_id`.
The test `the_collector_learns_nothing_that_people_wrote` in [`ironstar`](../ironstar/README.md) runs the program against a made-up collector and looks for what it wrote.
