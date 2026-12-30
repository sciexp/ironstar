//! The measurement that ironstar itself makes for the collector. What else is sent, and how, is in
//! `ironstar_telemetry`, and the count of what was written to the log in `ironstar_event_store`.
//!
//! `ironstar.query.duration` says how long a query took, and whether it succeeded. It says nothing
//! of the query itself.

use std::sync::LazyLock;
use std::time::Duration;

use ironstar_telemetry::LIMITS;
use opentelemetry::metrics::Histogram;
use opentelemetry::{KeyValue, global};

static QUERIES: LazyLock<Histogram<f64>> = LazyLock::new(|| {
    global::meter("ironstar")
        .f64_histogram("ironstar.query.duration")
        .with_unit("s")
        .with_boundaries(LIMITS.to_vec())
        .with_description("Time for a query")
        .build()
});

pub fn measure_query(took: Duration, succeeded: bool) {
    QUERIES.record(
        took.as_secs_f64(),
        &[KeyValue::new("ironstar.query.succeeded", succeeded)],
    );
}
