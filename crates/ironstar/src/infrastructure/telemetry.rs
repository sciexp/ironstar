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
//! Identifiers of people and things are among it: the number of a person, the names of streams,
//! and with the stream of an account the address of the sign-in server and his subject there.
//! What people wrote and asked is not. Messages stay in the program's own log, because an error
//! can repeat a part of a query.

use std::sync::LazyLock;
use std::time::{Duration, Instant};

use axum::extract::{MatchedPath, Request};
use axum::http::Method;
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
            .with_attribute(KeyValue::new("service.version", env!("CARGO_PKG_VERSION")))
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
            .with_filter(filter_fn(|what| what.is_span()))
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

static REQUESTS: LazyLock<Histogram<f64>> = LazyLock::new(|| {
    global::meter("ironstar")
        .f64_histogram("http.server.request.duration")
        .with_unit("s")
        .with_description("Time until the answer began")
        .build()
});

static QUERIES: LazyLock<Histogram<f64>> = LazyLock::new(|| {
    global::meter("ironstar")
        .f64_histogram("ironstar.query.duration")
        .with_unit("s")
        .with_description("Time for a query")
        .build()
});

const KNOWN: [Method; 5] = [
    Method::GET,
    Method::HEAD,
    Method::POST,
    Method::DELETE,
    Method::OPTIONS,
];

/// Measures each request. The route is named as in the program, not with the numbers that
/// somebody asked for, so there are only as many series as routes.
pub async fn measure(request: Request, next: Next) -> Response {
    let began = Instant::now();
    // Anybody can make up a method, and each would be a series of its own.
    let method = if KNOWN.contains(request.method()) {
        request.method().to_string()
    } else {
        "_OTHER".to_owned()
    };
    let route = request
        .extensions()
        .get::<MatchedPath>()
        .map_or("none", MatchedPath::as_str)
        .to_owned();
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
