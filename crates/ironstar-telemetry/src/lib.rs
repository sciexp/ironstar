//! What a program tells of itself, by OpenTelemetry.
//!
//! It sends to the collector that `OTEL_EXPORTER_OTLP_ENDPOINT` names, over HTTP and without
//! encryption, so the collector belongs on the same machine. Without that setting nothing is
//! sent. The other settings are those of OpenTelemetry too, `OTEL_SERVICE_NAME` for example.
//!
//! Sent are the measurements that the program and its crates make, and the program's own spans
//! if it takes [`Telemetry::layer`]. [`measure`] makes one for every request:
//! `http.server.request.duration`, how long until the answer began, by method, route and status.
//!
//! No identifier of a person or a thing is among it, and nothing that people wrote or asked: a
//! route is named as in the program. Spans of the libraries stay out, because the names in them
//! are not ours to choose. Messages stay in the program's own log, because an error can repeat a
//! part of what somebody sent.

use std::sync::LazyLock;
use std::time::{Duration, Instant};

use axum::extract::{MatchedPath, Request};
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
use tracing::Subscriber;
use tracing_subscriber::Layer;
use tracing_subscriber::filter::filter_fn;
use tracing_subscriber::registry::LookupSpan;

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

    /// Hands on the spans of the crates whose names begin with that of the program.
    pub fn layer<S>(&self) -> impl Layer<S> + use<S>
    where
        S: Subscriber + for<'a> LookupSpan<'a>,
    {
        let program = self.program;
        tracing_opentelemetry::layer()
            .with_tracer(self.spans.tracer(program))
            .with_filter(filter_fn(move |what| {
                what.is_span() && is_of(program, what.target())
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
pub fn known_method(request: &Request) -> &'static str {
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
