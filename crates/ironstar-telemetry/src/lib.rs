//! What a program tells of itself, by OpenTelemetry.
//!
//! It sends to the collector that `OTEL_EXPORTER_OTLP_ENDPOINT` names, over HTTP and without
//! encryption, so the collector belongs on the same machine. Without that setting nothing is
//! sent. The other settings are those of OpenTelemetry too, `OTEL_SERVICE_NAME` for example.
//!
//! Sent are the measurements that the program and its crates make, and spans if the program takes
//! [`Telemetry::layer`]. [`measure`] makes both for every request: the duration
//! `http.server.request.duration` by method, route and status, and one span with all that is known
//! of the request. What only the program knows, it adds by [`tell`].
//!
//! No identifier of a person or a thing is among it, and nothing that people wrote or asked: a
//! route is named as in the program. Spans of the libraries stay out, because the names in them
//! are not ours to choose. Messages stay in the program's own log, because an error can repeat a
//! part of what somebody sent. The log has the `request_id` of the span on each line of a request.

pub mod tell;

use std::cell::RefCell;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{Duration, Instant};

use axum::extract::{MatchedPath, Request};
use axum::http::HeaderValue;
use axum::http::header::CONTENT_TYPE;
use axum::middleware::Next;
use axum::response::Response;
use opentelemetry::metrics::Histogram;
use opentelemetry::trace::TracerProvider;
use opentelemetry::{KeyValue, global};
pub use opentelemetry_otlp::ExporterBuildError;
use opentelemetry_otlp::{MetricExporter, SpanExporter};
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::metrics::SdkMeterProvider;
use opentelemetry_sdk::trace::SdkTracerProvider;
use tracing::field::Empty;
use tracing::{Instrument, Level, Span, Subscriber};
use tracing_subscriber::Layer;
use tracing_subscriber::filter::filter_fn;
use tracing_subscriber::registry::LookupSpan;
use uuid::Uuid;

use crate::tell::{TOLD, Told};

/// What is sent while the program runs.
pub struct Telemetry {
    program: &'static str,
    spans: SdkTracerProvider,
    measurements: SdkMeterProvider,
}

impl Telemetry {
    /// Begins to send, if the environment names a collector. `program` is the name of the
    /// service, unless `OTEL_SERVICE_NAME` gives another one.
    ///
    /// # Errors
    ///
    /// When the settings of OpenTelemetry cannot be used.
    pub fn start(
        program: &'static str,
        version: &'static str,
    ) -> Result<Option<Self>, ExporterBuildError> {
        if std::env::var_os("OTEL_EXPORTER_OTLP_ENDPOINT").is_none_or(|place| place.is_empty()) {
            return Ok(None);
        }
        let mut resource = Resource::builder();
        if std::env::var_os("OTEL_SERVICE_NAME").is_none() {
            resource = resource.with_service_name(program);
        }
        let resource = resource
            .with_attribute(KeyValue::new("service.version", version))
            .build();
        let spans = SdkTracerProvider::builder()
            .with_resource(resource.clone())
            .with_batch_exporter(SpanExporter::builder().with_http().build()?)
            .build();
        let measurements = SdkMeterProvider::builder()
            .with_resource(resource)
            .with_periodic_exporter(MetricExporter::builder().with_http().build()?)
            .build();
        global::set_meter_provider(measurements.clone());
        Ok(Some(Self {
            program,
            spans,
            measurements,
        }))
    }

    /// Hands on the spans of the crates whose names begin with that of the program or with
    /// `ironstar`, to whom the span of the request belongs, down to the level `INFO`. A filter of the
    /// log belongs on the layer of the log: before all layers it would end the spans too.
    pub fn layer<S>(&self) -> impl Layer<S> + use<S>
    where
        S: Subscriber + for<'a> LookupSpan<'a>,
    {
        let program = self.program;
        tracing_opentelemetry::layer()
            .with_tracer(self.spans.tracer(program))
            .with_filter(filter_fn(move |what| {
                let from = what.target();
                what.is_span()
                    && *what.level() <= Level::INFO
                    && (is_of(program, from) || is_of("ironstar", from))
            }))
    }

    /// Sends what is left. Takes a few seconds at most, also when nobody listens.
    pub fn stop(self) {
        let limit = Duration::from_secs(3);
        for stopped in [
            self.spans.shutdown_with_timeout(limit),
            self.measurements.shutdown_with_timeout(limit),
        ] {
            if let Err(e) = stopped {
                tracing::warn!(error = %e, "Could not send the last telemetry");
            }
        }
    }
}

fn is_of(program: &str, target: &str) -> bool {
    let first = target.split("::").next().unwrap_or_default();
    let rest = first.strip_prefix(program);
    rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('_'))
}

/// The library's own limits are made for milliseconds, and nearly every request would be under
/// the first. These are the ones that OpenTelemetry recommends for the time of a request.
pub const LIMITS: [f64; 14] = [
    0.005, 0.01, 0.025, 0.05, 0.075, 0.1, 0.25, 0.5, 0.75, 1.0, 2.5, 5.0, 7.5, 10.0,
];

static REQUESTS: LazyLock<Histogram<f64>> = LazyLock::new(|| {
    global::meter("ironstar")
        .f64_histogram("http.server.request.duration")
        .with_unit("s")
        .with_boundaries(LIMITS.to_vec())
        .with_description("Time until the answer began")
        .build()
});

/// Anybody can make up a method, and each would be a series of its own.
fn known_method(request: &Request) -> &'static str {
    match request.method().as_str() {
        "GET" => "GET",
        "HEAD" => "HEAD",
        "POST" => "POST",
        "PUT" => "PUT",
        "DELETE" => "DELETE",
        "OPTIONS" => "OPTIONS",
        _ => "_OTHER",
    }
}

/// The route as it is named in the program, without what somebody put in its place.
fn route(request: &Request) -> &str {
    let matched = request.extensions().get::<MatchedPath>();
    matched.map_or("none", MatchedPath::as_str)
}

static OPEN: AtomicI64 = AtomicI64::new(0);

/// One more request is being answered, as long as this is there.
struct Open(i64);

impl Open {
    fn one_more() -> Self {
        Self(OPEN.fetch_add(1, Ordering::Relaxed) + 1)
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        OPEN.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Measures each request, and gives it a span and a name of its own. Both end when the answer
/// begins, so an open event stream is not a long request.
///
/// The route is named as in the program, not with the numbers that somebody asked for, so there are
/// only as many series as routes. The name goes back in the header `x-request-id`; one that comes
/// with the request is not read, because whoever asks could put anything there.
///
/// This belongs around all routes and outside everything that tells something of the request:
/// `ironstar-door` finds the span as the current one.
pub async fn measure(request: Request, next: Next) -> Response {
    let began = Instant::now();
    let open = Open::one_more();
    let (method, route) = (known_method(&request), route(&request).to_owned());
    let id = Uuid::now_v7();
    let span = tracing::info_span!(
        "request",
        otel.name = format!("{method} {route}"),
        otel.kind = "server",
        otel.status_code = Empty,
        http.request.method = method,
        http.route = route,
        http.response.status_code = Empty,
        error.type = Empty,
        request_id = %id,
        app.requests.open = open.0,
        app.answer.stream = Empty,
        app.way = Empty,
        app.command = Empty,
        app.command.kind = Empty,
        app.outcome = Empty,
        app.refused.by = Empty,
        app.events.written = Empty,
    );
    let answering = async {
        let answer = next.run(request).await;
        (answer, TOLD.with(RefCell::take))
    };
    let answering = TOLD.scope(
        RefCell::new(Told {
            id: Some(id),
            ..Told::default()
        }),
        answering,
    );
    let (mut answer, told) = answering.instrument(span.clone()).await;
    let status = answer.status();
    note(&span, &answer, &told);
    drop(span);
    REQUESTS.record(
        began.elapsed().as_secs_f64(),
        &[
            KeyValue::new("http.request.method", method),
            KeyValue::new("http.route", route),
            KeyValue::new("http.response.status_code", i64::from(status.as_u16())),
        ],
    );
    if let Ok(id) = HeaderValue::from_str(&id.to_string()) {
        answer.headers_mut().insert("x-request-id", id);
    }
    answer
}

fn note(span: &Span, answer: &Response, told: &Told) {
    let status = answer.status();
    // An unsigned number would arrive as a text.
    span.record("http.response.status_code", i64::from(status.as_u16()));
    let kind = answer.headers().get(CONTENT_TYPE);
    let is_stream = kind.is_some_and(|kind| kind.as_bytes().starts_with(b"text/event-stream"));
    span.record("app.answer.stream", is_stream);
    if let Some(kind) = told.kind {
        span.record("app.command.kind", kind);
    }
    if told.wrote > 0 {
        span.record("app.events.written", told.wrote);
    }
    // A page can say in an answer with 200 that something was refused or failed.
    let has_failed = status.is_server_error() || told.failed.is_some();
    let is_refused = status.is_client_error() || told.refused.is_some();
    let outcome = match (has_failed, is_refused, told.repeated) {
        (true, ..) => "failed",
        (_, true, _) => "refused",
        (.., true) => "repeated",
        _ if told.nothing && told.wrote == 0 => "nothing",
        _ => "done",
    };
    span.record("app.outcome", outcome);
    if has_failed {
        span.record("otel.status_code", "ERROR");
        match told.failed {
            Some(kind) => span.record("error.type", kind),
            None => span.record("error.type", status.as_str()),
        };
    } else if let Some(rule) = told.refused {
        span.record("app.refused.by", rule);
    }
}
