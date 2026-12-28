//! Analytics domain: Catalog aggregate, QuerySession aggregate, Chart values.
//!
//! This crate contains the analytics bounded context for ironstar, including
//! value objects (QueryId, DatasetRef, SqlQuery, ChartConfig), the Catalog and
//! QuerySession aggregates, workflow pipeline, and read-side views.
//!
//! The choice of a catalog is stored, and no query uses it: it is left from a
//! version that asked DuckLake catalogs. The program does not use [`workflow`]
//! either, and gives no query a `ChartConfig`.

pub mod catalog;
pub mod errors;
pub mod query_session;
pub mod values;
pub mod views;
pub mod workflow;

// Re-export errors
pub use errors::{
    AnalyticsError, AnalyticsErrorKind, AnalyticsValidationError, AnalyticsValidationErrorKind,
};

// Re-export values
pub use values::{
    ChartConfig, ChartType, DATASET_REF_MAX_LENGTH, DatasetRef, QueryId, SQL_QUERY_MAX_LENGTH,
    SqlQuery,
};

// Re-export workflow types and functions
pub use workflow::{
    ChartData, DatasetSchema, QueryExecutor, QueryResult, SchemaLoader, WorkflowResult,
    execute_workflow, transform_for_chart, validate_schema_compatibility, validate_workflow_inputs,
};
