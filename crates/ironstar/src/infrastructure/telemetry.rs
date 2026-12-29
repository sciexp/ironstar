//! What the program tells of itself, by OpenTelemetry.
//!
//! It sends to the collector that `OTEL_EXPORTER_OTLP_ENDPOINT` names, over HTTP and without
//! encryption, so the collector belongs on the same machine. Without that setting nothing is
//! sent. The other settings are those of OpenTelemetry too, `OTEL_SERVICE_NAME` for example.
//!
//! Sent are the course of each request and three measurements:
//!
//! - `http.server.request.duration`: how long until the answer began, by method, route and
//!   status
//! - `ironstar.events`: what was written to the log, by kind
//! - `ironstar.query.duration`: how long a query took, and whether it succeeded
//!
//! No identifier of a person or a thing is among it, and nothing that people wrote or asked: a
//! route is named as in the program, and a stream by its kind. Spans of the libraries stay out,
//! because the names in them are not ours to choose: that of a table holds the identifier of a run. Messages stay in the program's own log, because an error
//! can repeat a part of a query.

use std::sync::LazyLock;
use std::time::{Duration, Instant};

use axum::extract::{MatchedPath, Request};
use axum::middleware::Next;
use axum::response::Response;
use opentelemetry::metrics::Histogram;
use opentelemetry::trace::TracerProvider;
use opentelemetry::{KeyValue, global};
use opentelemetry_otlp::{ExporterBuildError, MetricExporter, SpanExporter};
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::metrics::SdkMeterProvider;
use opentelemetry_sdk::trace::SdkTracerProvider;
use tracing::Subscriber;
use tracing_subscriber::Layer;
use tracing_subscriber::filter::filter_fn;
use tracing_subscriber::registry::LookupSpan;

pub struct Telemetry {
    spans: SdkTracerProvider,
    measurements: SdkMeterProvider,
}

impl Telemetry {
    /// Begins to send, if the environment names a collector.
    ///
    /// # Errors
    ///
    /// When the settings of OpenTelemetry cannot be used.
    pub fn start() -> Result<Option<Self>, ExporterBuildError> {
        if std::env::var_os("OTEL_EXPORTER_OTLP_ENDPOINT").is_none_or(|place| place.is_empty()) {
            return Ok(None);
        }
        let mut resource = Resource::builder();
        if std::env::var_os("OTEL_SERVICE_NAME").is_none() {
            resource = resource.with_service_name("ironstar");
        }
        let resource = resource
            .with_attribute(KeyValue::new("service.version", crate::VERSION))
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
            spans,
            measurements,
        }))
    }

    /// Hands the spans of `tracing` on.
    pub fn layer<S>(&self) -> impl Layer<S> + use<S>
    where
        S: Subscriber + for<'a> LookupSpan<'a>,
    {
        tracing_opentelemetry::layer()
            .with_tracer(self.spans.tracer("ironstar"))
            .with_filter(filter_fn(|what| {
                what.is_span() && is_our_own(what.target())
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

fn is_our_own(target: &str) -> bool {
    let first = target.split("::").next();
    first.is_some_and(|name| name == "ironstar" || name.starts_with("ironstar_"))
}

/// The library's own limits are made for milliseconds, and nearly every request would be under
/// the first. These are the ones that OpenTelemetry recommends for the time of a request.
const LIMITS: [f64; 14] = [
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

static QUERIES: LazyLock<Histogram<f64>> = LazyLock::new(|| {
    global::meter("ironstar")
        .f64_histogram("ironstar.query.duration")
        .with_unit("s")
        .with_boundaries(LIMITS.to_vec())
        .with_description("Time for a query")
        .build()
});

/// Anybody can make up a method, and each would be a series of its own.
pub fn known_method(request: &Request) -> &'static str {
    match request.method().as_str() {
        "GET" => "GET",
        "HEAD" => "HEAD",
        "POST" => "POST",
        "DELETE" => "DELETE",
        "OPTIONS" => "OPTIONS",
        _ => "_OTHER",
    }
}

/// The route as it is named in the program, without what somebody put in its place.
pub fn route(request: &Request) -> &str {
    let matched = request.extensions().get::<MatchedPath>();
    matched.map_or("none", MatchedPath::as_str)
}

/// Measures each request. The route is named as in the program, not with the numbers that
/// somebody asked for, so there are only as many series as routes.
pub async fn measure(request: Request, next: Next) -> Response {
    let began = Instant::now();
    let (method, route) = (known_method(&request), route(&request).to_owned());
    let answer = next.run(request).await;
    REQUESTS.record(
        began.elapsed().as_secs_f64(),
        &[
            KeyValue::new("http.request.method", method),
            KeyValue::new("http.route", route),
            KeyValue::new(
                "http.response.status_code",
                i64::from(answer.status().as_u16()),
            ),
        ],
    );
    answer
}

pub fn measure_query(took: Duration, succeeded: bool) {
    QUERIES.record(
        took.as_secs_f64(),
        &[KeyValue::new("ironstar.query.succeeded", succeeded)],
    );
}
