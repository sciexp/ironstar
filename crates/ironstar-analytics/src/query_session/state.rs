//! State types for the QuerySession aggregate.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::commands::QuerySessionCommand;
use super::events::QuerySessionEvent;
use crate::values::{ChartConfig, DatasetRef, QueryId, SqlQuery};

/// Lifecycle status of a query session.
///
/// This is a sum type representing the discrete states a session can be in.
/// Each variant carries the data relevant to that state, making illegal
/// states unrepresentable.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum QuerySessionStatus {
    /// No active query. Ready to accept StartQuery.
    #[default]
    Idle,

    /// Query submitted, waiting for execution to begin.
    Pending {
        query_id: QueryId,
        sql: SqlQuery,
        dataset_ref: Option<DatasetRef>,
        chart_config: Option<ChartConfig>,
        started_at: DateTime<Utc>,
    },

    /// Query is currently executing.
    Executing {
        query_id: QueryId,
        sql: SqlQuery,
        dataset_ref: Option<DatasetRef>,
        chart_config: Option<ChartConfig>,
        started_at: DateTime<Utc>,
        began_at: DateTime<Utc>,
    },

    /// Query completed successfully.
    Completed {
        query_id: QueryId,
        row_count: usize,
        duration_ms: u64,
        completed_at: DateTime<Utc>,
    },

    /// Query execution failed.
    Failed {
        query_id: QueryId,
        error: String,
        failed_at: DateTime<Utc>,
    },

    /// Query was canceled.
    Canceled {
        query_id: QueryId,
        reason: Option<String>,
        canceled_at: DateTime<Utc>,
    },
}

impl QuerySessionStatus {
    /// Whether an event can follow this status, and is about the same query. An event that
    /// does not fit leaves the state as it was.
    pub(crate) fn fits(&self, event: &QuerySessionEvent) -> bool {
        use QuerySessionEvent as E;
        match (self, event) {
            (
                Self::Idle | Self::Completed { .. } | Self::Failed { .. } | Self::Canceled { .. },
                E::QueryStarted { .. },
            ) => true,
            (
                Self::Pending { query_id, .. },
                E::ExecutionBegan {
                    query_id: other, ..
                },
            )
            | (
                Self::Executing { query_id, .. },
                E::QueryCompleted {
                    query_id: other, ..
                },
            )
            | (
                Self::Pending { query_id, .. } | Self::Executing { query_id, .. },
                E::QueryFailed {
                    query_id: other, ..
                }
                | E::QueryCanceled {
                    query_id: other, ..
                },
            ) => query_id == other,
            _ => false,
        }
    }

    /// Check if this is the idle state.
    #[must_use]
    pub fn is_idle(&self) -> bool {
        matches!(self, Self::Idle)
    }

    /// Check if a query is in progress (pending or executing).
    #[must_use]
    pub fn is_in_progress(&self) -> bool {
        matches!(self, Self::Pending { .. } | Self::Executing { .. })
    }

    /// Check if this is a terminal state (completed, failed, or canceled).
    #[must_use]
    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            Self::Completed { .. } | Self::Failed { .. } | Self::Canceled { .. }
        )
    }

    /// Get the current query ID if one exists.
    #[must_use]
    pub fn query_id(&self) -> Option<QueryId> {
        match self {
            Self::Idle => None,
            Self::Pending { query_id, .. }
            | Self::Executing { query_id, .. }
            | Self::Completed { query_id, .. }
            | Self::Failed { query_id, .. }
            | Self::Canceled { query_id, .. } => Some(*query_id),
        }
    }

    /// Get the state name for error messages.
    #[must_use]
    pub fn state_name(&self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Pending { .. } => "pending",
            Self::Executing { .. } => "executing",
            Self::Completed { .. } => "completed",
            Self::Failed { .. } => "failed",
            Self::Canceled { .. } => "canceled",
        }
    }
}

/// State of a query session, derived from events.
///
/// The state contains the current status and any metadata tracked
/// across the session lifecycle.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuerySessionState {
    /// Current lifecycle status.
    pub status: QuerySessionStatus,
    /// How many queries have completed or failed. Canceled ones are not counted.
    pub query_count: usize,
}

impl QuerySessionState {
    /// The command that the program gives when it starts, if one is needed. The program is not
    /// running any query at that moment, so a query that the log still calls open was cut off.
    /// That query is ended as failed, because it stands in the way of every other.
    #[must_use]
    pub fn on_start(&self, now: DateTime<Utc>) -> Option<QuerySessionCommand> {
        match &self.status {
            QuerySessionStatus::Pending { query_id, .. }
            | QuerySessionStatus::Executing { query_id, .. } => {
                Some(QuerySessionCommand::FailQuery {
                    query_id: *query_id,
                    error: "the program stopped".to_owned(),
                    failed_at: now,
                })
            }
            _ => None,
        }
    }

    /// Check if the session is idle.
    #[must_use]
    pub fn is_idle(&self) -> bool {
        self.status.is_idle()
    }

    /// Check if a query is in progress.
    #[must_use]
    pub fn is_in_progress(&self) -> bool {
        self.status.is_in_progress()
    }

    /// Check if the session is in a terminal state.
    #[must_use]
    pub fn is_terminal(&self) -> bool {
        self.status.is_terminal()
    }

    /// Get the current query ID if one exists.
    #[must_use]
    pub fn current_query_id(&self) -> Option<QueryId> {
        self.status.query_id()
    }
}
