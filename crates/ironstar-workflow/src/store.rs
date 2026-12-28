//! Where duroxide keeps its workflows: in the file of the log.
//!
//! duroxide brings a store for SQLite through `sqlx`. This is that store with its SQL
//! (duroxide 0.2.1, `src/providers/sqlite.rs`, MIT, Microsoft Corporation) on the database of
//! ironstar. It differs in three things: a start can be written in a transaction of the caller
//! ([`WorkflowStore::start_in`]), looking for work takes no lock as long as there is none, and
//! the tables have names of their own, because ironstar has `sessions` already.
//!
//! `tests/duroxide.rs` runs duroxide's own tests for stores on it.

use duroxide::providers::{
    DeleteInstanceResult, DispatcherCapabilityFilter, ExecutionInfo, ExecutionMetadata,
    InstanceFilter, InstanceInfo, KvEntry, OrchestrationItem, Provider, ProviderAdmin,
    ProviderError, PruneOptions, PruneResult, QueueDepths, ScheduledActivityIdentifier,
    SessionFetchConfig, SystemMetrics, TagFilter, WorkItem,
};
use duroxide::{Event, EventKind, SystemStats};
use ironstar_database::{Database, DatabaseError, Row, Value, Writing, get};
use std::collections::HashMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The tables of the workflows. A program runs them as one of its scripts, so once a
/// file was made with it, what it does never changes: something new gets a script of its own.
pub const WORKFLOWS_MIGRATION_SQL: &str = include_str!("workflows_migration.sql");

const DEFAULT_BULK_OPERATION_LIMIT: u32 = 1000;

macro_rules! vals {
    ($($v:expr),* $(,)?) => { vec![$(Value::from($v)),*] };
}

type Res<T> = Result<T, ProviderError>;

#[derive(Clone, Debug)]
pub struct WorkflowStore {
    database: Database,
}

fn err(op: &'static str) -> impl Fn(DatabaseError) -> ProviderError {
    move |e| match e.breaks_a_rule() {
        true => ProviderError::permanent(op, format!("Constraint violation: {e}")),
        false => ProviderError::retryable(op, e.to_string()),
    }
}

fn now_millis() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_millis() as i64)
}

fn timestamp_after(d: Duration) -> i64 {
    now_millis().saturating_add(d.as_millis().min(i64::MAX as u128) as i64)
}

fn lock_token() -> String {
    format!("lock_{}", uuid::Uuid::new_v4())
}

fn ids(list: &[String]) -> Vec<Value> {
    list.iter().map(|s| s.as_str().into()).collect()
}

fn marks(n: usize) -> String {
    vec!["?"; n].join(",")
}

fn text(row: &Row, i: usize) -> String {
    get(row, i).unwrap_or_default()
}

fn int(row: &Row, i: usize) -> i64 {
    get(row, i).unwrap_or(0)
}

fn json(op: &'static str, item: &WorkItem) -> Res<String> {
    serde_json::to_string(item)
        .map_err(|e| ProviderError::permanent(op, format!("Serialization error: {e}")))
}

/// The instance whose orchestrator queue receives this item.
fn target_instance(item: &WorkItem) -> Option<&str> {
    Some(match item {
        WorkItem::StartOrchestration { instance, .. }
        | WorkItem::ActivityCompleted { instance, .. }
        | WorkItem::ActivityFailed { instance, .. }
        | WorkItem::TimerFired { instance, .. }
        | WorkItem::ExternalRaised { instance, .. }
        | WorkItem::QueueMessage { instance, .. }
        | WorkItem::CancelInstance { instance, .. }
        | WorkItem::ContinueAsNew { instance, .. } => instance,
        WorkItem::SubOrchCompleted {
            parent_instance, ..
        }
        | WorkItem::SubOrchFailed {
            parent_instance, ..
        } => parent_instance,
        _ => return None,
    })
}

const INSERT_ORCH: &str =
    "INSERT INTO orchestrator_queue (instance_id, work_item, visible_at) VALUES (?, ?, ?)";
const INSERT_WORKER: &str = "INSERT INTO worker_queue \
    (work_item, visible_at, instance_id, execution_id, activity_id, session_id, tag) VALUES (?, ?, ?, ?, ?, ?, ?)";
const SELECT_HISTORY: &str =
    "SELECT event_data FROM history WHERE instance_id = ? AND execution_id = ? ORDER BY event_id";
const LATEST_EXECUTION: &str =
    "SELECT COALESCE(MAX(execution_id), 1) FROM executions WHERE instance_id = ?";
const TOUCH_SESSION: &str = "UPDATE workflow_sessions SET last_activity_at = ?1 WHERE session_id = ?2 AND locked_until > ?1";

fn worker_row(op: &'static str, item: &WorkItem) -> Res<Vec<Value>> {
    let work_item = json(op, item)?;
    let now = now_millis();
    Ok(match item {
        WorkItem::ActivityExecute {
            instance,
            execution_id,
            id,
            session_id,
            tag,
            ..
        } => vals![
            work_item,
            now,
            instance.as_str(),
            *execution_id as i64,
            *id as i64,
            session_id.as_deref(),
            tag.as_deref()
        ],
        _ => vals![
            work_item,
            now,
            Value::Null,
            Value::Null,
            Value::Null,
            Value::Null,
            Value::Null
        ],
    })
}

fn decode_events(rows: &[Row]) -> Result<Vec<Event>, String> {
    rows.iter()
        .enumerate()
        .map(|(i, r)| {
            serde_json::from_str(&text(r, 0))
                .map_err(|e| format!("Failed to deserialize history event at position {i}: {e}"))
        })
        .collect()
}

fn event_type(kind: &EventKind) -> &'static str {
    match kind {
        EventKind::OrchestrationStarted { .. } => "OrchestrationStarted",
        EventKind::OrchestrationCompleted { .. } => "OrchestrationCompleted",
        EventKind::OrchestrationFailed { .. } => "OrchestrationFailed",
        EventKind::OrchestrationContinuedAsNew { .. } => "OrchestrationContinuedAsNew",
        EventKind::ActivityScheduled { .. } => "ActivityScheduled",
        EventKind::ActivityCompleted { .. } => "ActivityCompleted",
        EventKind::ActivityFailed { .. } => "ActivityFailed",
        EventKind::ActivityCancelRequested { .. } => "ActivityCancelRequested",
        EventKind::TimerCreated { .. } => "TimerCreated",
        EventKind::TimerFired { .. } => "TimerFired",
        EventKind::ExternalSubscribed { .. } => "ExternalSubscribed",
        EventKind::ExternalEvent { .. } => "ExternalEvent",
        EventKind::SubOrchestrationScheduled { .. } => "SubOrchestrationScheduled",
        EventKind::SubOrchestrationCompleted { .. } => "SubOrchestrationCompleted",
        EventKind::SubOrchestrationFailed { .. } => "SubOrchestrationFailed",
        EventKind::SubOrchestrationCancelRequested { .. } => "SubOrchestrationCancelRequested",
        EventKind::OrchestrationCancelRequested { .. } => "OrchestrationCancelRequested",
        EventKind::ExternalSubscribedCancelled { .. } => "ExternalSubscribedCancelled",
        EventKind::QueueSubscribed { .. } => "ExternalSubscribedPersistent",
        EventKind::QueueEventDelivered { .. } => "ExternalEventPersistent",
        EventKind::QueueSubscriptionCancelled { .. } => "ExternalSubscribedPersistentCancelled",
        EventKind::OrchestrationChained { .. } => "OrchestrationChained",
        EventKind::CustomStatusUpdated { .. } => "CustomStatusUpdated",
        EventKind::KeyValueSet { .. } => "KeyValueSet",
        EventKind::KeyValueCleared { .. } => "KeyValueCleared",
        EventKind::KeyValuesCleared => "KeyValuesCleared",
    }
}

async fn append_history(
    tx: &Writing<'_>,
    op: &'static str,
    instance: &str,
    execution_id: u64,
    events: &[Event],
) -> Res<()> {
    let fail = |m: String| ProviderError::permanent(op, format!("Failed to append history: {m}"));
    if events.iter().any(|e| e.event_id() == 0) {
        return Err(fail("event_id must be set by runtime".into()));
    }
    for event in events {
        tx.change(
            "INSERT INTO history (instance_id, execution_id, event_id, event_type, event_data) VALUES (?, ?, ?, ?, ?)",
            vals![
                instance,
                execution_id as i64,
                event.event_id() as i64,
                event_type(&event.kind),
                serde_json::to_string(event).map_err(|e| fail(e.to_string()))?,
            ],
        )
        .await
        .map_err(|e| fail(e.to_string()))?;
    }
    Ok(())
}

fn tag_clause(filter: &TagFilter, start: usize) -> String {
    let list = |n: usize| {
        (0..n)
            .map(|i| format!("?{}", start + i))
            .collect::<Vec<_>>()
            .join(", ")
    };
    match filter {
        TagFilter::DefaultOnly => "q.tag IS NULL".into(),
        TagFilter::Tags(set) => format!("q.tag IN ({})", list(set.len())),
        TagFilter::DefaultAnd(set) => format!("(q.tag IS NULL OR q.tag IN ({}))", list(set.len())),
        TagFilter::Any => "1".into(),
        TagFilter::None => "0".into(),
    }
}

impl WorkflowStore {
    /// The tables are there already: [`WORKFLOWS_MIGRATION_SQL`].
    #[must_use]
    pub fn new(database: Database) -> Self {
        Self { database }
    }

    /// Lets go of everything that is being worked on. Only the program that has the database
    /// open works, so what is locked when it starts was locked by one that is gone. Without
    /// this a workflow would wait until the time of its lock is over.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub async fn free_all(&self) -> Result<(), DatabaseError> {
        let writing = self.database.write().await?;
        writing.change("DELETE FROM instance_locks", ()).await?;
        for queue in ["orchestrator_queue", "worker_queue"] {
            let sql = format!("UPDATE {queue} SET lock_token = NULL, locked_until = NULL");
            writing.change(&sql, ()).await?;
        }
        writing.commit().await
    }

    /// Lets go of what this program held when it was stopped, as if it had not been fetched. duroxide
    /// ends a workflow whose step was fetched too often, and that is meant for steps that bring
    /// the program down, which never get here.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub async fn give_back(&self) -> Result<(), DatabaseError> {
        let writing = self.database.write().await?;
        writing.change("DELETE FROM instance_locks", ()).await?;
        for queue in ["orchestrator_queue", "worker_queue"] {
            let sql = format!(
                "UPDATE {queue} SET lock_token = NULL, locked_until = NULL, \
                 attempt_count = MAX(0, attempt_count - 1) WHERE lock_token IS NOT NULL"
            );
            writing.change(&sql, ()).await?;
        }
        writing.commit().await
    }

    /// With what a workflow was begun that has failed, and why it has.
    pub(crate) async fn given_up(&self, workflow: &str) -> Result<(String, String), String> {
        let first = self
            .database
            .row(
                "SELECT event_data FROM history WHERE instance_id = ?
                 ORDER BY execution_id, event_id LIMIT 1",
                [workflow],
            )
            .await
            .map_err(|e| e.to_string())?;
        let first = first.map(|row| text(&row, 0)).unwrap_or_default();
        let first: Event = serde_json::from_str(&first).map_err(|e| e.to_string())?;
        let EventKind::OrchestrationStarted { input, .. } = first.kind else {
            return Err("its history does not begin with its start".into());
        };
        let why = self
            .database
            .row(
                "SELECT output FROM executions WHERE instance_id = ?
                 ORDER BY execution_id DESC LIMIT 1",
                [workflow],
            )
            .await
            .map_err(|e| e.to_string())?;
        Ok((input, why.map(|row| text(&row, 0)).unwrap_or_default()))
    }

    /// Writes the start of a workflow in a transaction that the caller commits. It begins when
    /// that is saved, and never without it.
    ///
    /// # Errors
    ///
    /// When it cannot be written.
    pub async fn start_in(
        writing: &Writing<'_>,
        workflow: &str,
        kind: &str,
        input: String,
    ) -> Result<(), DatabaseError> {
        let start = WorkItem::StartOrchestration {
            instance: workflow.to_owned(),
            orchestration: kind.to_owned(),
            input,
            version: None,
            parent_instance: None,
            parent_id: None,
            parent_execution_id: None,
            execution_id: duroxide::INITIAL_EXECUTION_ID,
        };
        let start = serde_json::to_string(&start).map_err(std::io::Error::from)?;
        let with = vals![workflow, start, now_millis()];
        writing.change(INSERT_ORCH, with).await?;
        Ok(())
    }

    /// Whether there is something in a queue. Asking takes no lock, and there mostly is not.
    async fn waits(&self, queue: &str, op: &'static str) -> Res<bool> {
        let sql = format!("SELECT 1 FROM {queue} WHERE visible_at <= ? LIMIT 1");
        let row = self.database.row(&sql, vals![now_millis()]).await;
        Ok(row.map_err(err(op))?.is_some())
    }
}

#[async_trait::async_trait]
impl Provider for WorkflowStore {
    fn name(&self) -> &str {
        "ironstar"
    }

    fn version(&self) -> &str {
        env!("CARGO_PKG_VERSION")
    }

    async fn fetch_orchestration_item(
        &self,
        lock_timeout: Duration,
        _poll_timeout: Duration,
        filter: Option<&DispatcherCapabilityFilter>,
    ) -> Res<Option<(OrchestrationItem, String, u32)>> {
        const OP: &str = "fetch_orchestration_item";
        let range = match filter.map(|f| f.supported_duroxide_versions.first()) {
            Some(None) => return Ok(None), // supports nothing
            Some(range) => range,
            None => None,
        };
        if !self.waits("orchestrator_queue", OP).await? {
            return Ok(None);
        }

        let tx = self.database.write().await.map_err(err(OP))?;
        let now = now_millis();
        let row = if let Some(r) = range {
            let pack = |v: &semver::Version| v.major as i64 * 1_000_000 + v.minor as i64 * 1_000 + v.patch as i64;
            tx.row(
                r#"
                SELECT q.instance_id
                FROM orchestrator_queue q
                LEFT JOIN instance_locks il ON q.instance_id = il.instance_id
                LEFT JOIN instances i ON q.instance_id = i.instance_id
                LEFT JOIN executions e ON i.instance_id = e.instance_id AND i.current_execution_id = e.execution_id
                WHERE q.visible_at <= ?1
                  AND (il.instance_id IS NULL OR il.locked_until <= ?1)
                  AND (
                    e.duroxide_version_major IS NULL
                    OR (e.duroxide_version_major * 1000000 + e.duroxide_version_minor * 1000 + e.duroxide_version_patch) BETWEEN ?2 AND ?3
                  )
                ORDER BY q.id
                LIMIT 1
                "#,
                vals![now, pack(&r.min), pack(&r.max)],
            )
            .await
        } else {
            tx.row(
                r#"
                SELECT q.instance_id
                FROM orchestrator_queue q
                LEFT JOIN instance_locks il ON q.instance_id = il.instance_id
                WHERE q.visible_at <= ?1
                  AND (il.instance_id IS NULL OR il.locked_until <= ?1)
                ORDER BY q.id
                LIMIT 1
                "#,
                vals![now],
            )
            .await
        }
        .map_err(err(OP))?;

        let Some(row) = row else {
            tx.undo().await;
            return Ok(None);
        };
        let instance: String = get(&row, 0).map_err(err(OP))?;
        let token = lock_token();

        let locked = tx
            .change(
                r#"
                INSERT INTO instance_locks (instance_id, lock_token, locked_until, locked_at)
                VALUES (?1, ?2, ?3, ?4)
                ON CONFLICT(instance_id) DO UPDATE
                SET lock_token = ?2, locked_until = ?3, locked_at = ?4
                WHERE locked_until <= ?4
                "#,
                vals![
                    instance.as_str(),
                    token.as_str(),
                    timestamp_after(lock_timeout),
                    now
                ],
            )
            .await
            .map_err(err(OP))?;
        if locked == 0 {
            tx.undo().await;
            return Ok(None);
        }

        tx.change(
            r#"
            UPDATE orchestrator_queue
            SET lock_token = ?1, attempt_count = attempt_count + 1
            WHERE instance_id = ?2 AND visible_at <= ?3
            "#,
            vals![token.as_str(), instance.as_str(), now],
        )
        .await
        .map_err(err(OP))?;
        let rows = tx
            .rows(
                "SELECT id, work_item, attempt_count FROM orchestrator_queue WHERE lock_token = ?1 ORDER BY id",
                vals![token.as_str()],
            )
            .await
            .map_err(err(OP))?;
        if rows.is_empty() {
            tx.undo().await;
            return Ok(None);
        }
        let attempts = rows.iter().map(|r| int(r, 2) as u32).max().unwrap_or(0);
        let messages: Vec<WorkItem> = rows
            .iter()
            .filter_map(|r| {
                let read = serde_json::from_str(&text(r, 1));
                read.inspect_err(|error| tracing::warn!(%error, "A message to a workflow cannot be read and is dropped"))
                    .ok()
            })
            .collect();

        let info = tx
            .row(
                "SELECT orchestration_name, orchestration_version, current_execution_id FROM instances WHERE instance_id = ?1",
                vals![instance.as_str()],
            )
            .await
            .map_err(err(OP))?;

        let (name, version, execution_id, history) = if let Some(info) = info {
            let name: String = get(&info, 0).map_err(err(OP))?;
            let version = get::<Option<String>>(&info, 1)
                .ok()
                .flatten()
                .unwrap_or_else(|| "unknown".into());
            let execution_id = int(&info, 2);
            let rows = tx
                .rows(SELECT_HISTORY, vals![instance.as_str(), execution_id])
                .await
                .map_err(err(OP))?;
            match decode_events(&rows) {
                Ok(history) => (name, version, execution_id as u64, history),
                Err(e) => {
                    // Keep the lock and the raised attempt count, so that the poison check is reached.
                    tx.commit().await.map_err(err(OP))?;
                    let item = OrchestrationItem {
                        instance,
                        orchestration_name: name,
                        execution_id: execution_id as u64,
                        version,
                        history: vec![],
                        messages,
                        history_error: Some(format!("Failed to deserialize history: {e}")),
                        kv_snapshot: HashMap::new(),
                    };
                    return Ok(Some((item, token, attempts)));
                }
            }
        } else {
            let latest = tx
                .row(LATEST_EXECUTION, vals![instance.as_str()])
                .await
                .map_err(err(OP))?;
            let latest = latest.map_or(1, |r| int(&r, 0));
            let rows = tx
                .rows(SELECT_HISTORY, vals![instance.as_str(), latest])
                .await
                .map_err(err(OP))?;
            let history = decode_events(&rows).unwrap_or_default();
            let started = history.iter().find_map(|e| match &e.kind {
                EventKind::OrchestrationStarted { name, version, .. } => {
                    Some((name.clone(), version.clone()))
                }
                _ => None,
            });
            let start = messages.iter().find_map(|m| match m {
                WorkItem::StartOrchestration {
                    orchestration,
                    version,
                    ..
                }
                | WorkItem::ContinueAsNew {
                    orchestration,
                    version,
                    ..
                } => Some((
                    orchestration.clone(),
                    version.clone().unwrap_or_else(|| "unknown".into()),
                )),
                _ => None,
            });
            if let Some((name, version)) = started {
                (name, version, 1, history)
            } else if let Some((name, version)) = start {
                (name, version, 1, vec![])
            } else if messages
                .iter()
                .all(|m| matches!(m, WorkItem::QueueMessage { .. }))
            {
                // Events raised before the orchestration started are dropped.
                for table in ["orchestrator_queue", "instance_locks"] {
                    tx.change(
                        &format!("DELETE FROM {table} WHERE lock_token = ?1"),
                        vals![token.as_str()],
                    )
                    .await
                    .map_err(err(OP))?;
                }
                tx.commit().await.map_err(err(OP))?;
                return Ok(None);
            } else {
                // Items racing with StartOrchestration stay queued for the next poll.
                tx.undo().await;
                return Ok(None);
            }
        };

        let kv_snapshot = tx
            .rows(
                "SELECT key, value, last_updated_at_ms FROM kv_store WHERE instance_id = ?",
                vals![instance.as_str()],
            )
            .await
            .map_err(err(OP))?
            .iter()
            .map(|r| {
                (
                    text(r, 0),
                    KvEntry {
                        value: text(r, 1),
                        last_updated_at_ms: int(r, 2) as u64,
                    },
                )
            })
            .collect();
        tx.commit().await.map_err(err(OP))?;

        let item = OrchestrationItem {
            instance,
            orchestration_name: name,
            execution_id,
            version,
            history,
            messages,
            history_error: None,
            kv_snapshot,
        };
        Ok(Some((item, token, attempts)))
    }

    async fn ack_orchestration_item(
        &self,
        lock_token: &str,
        execution_id: u64,
        history_delta: Vec<Event>,
        worker_items: Vec<WorkItem>,
        orchestrator_items: Vec<WorkItem>,
        metadata: ExecutionMetadata,
        cancelled_activities: Vec<ScheduledActivityIdentifier>,
    ) -> Res<()> {
        const OP: &str = "ack_orchestration_item";
        let tx = self.database.write().await.map_err(err(OP))?;
        let exec_id = execution_id as i64;

        let Some(row) = tx
            .row(
                "SELECT instance_id FROM instance_locks WHERE lock_token = ?",
                vals![lock_token],
            )
            .await
            .map_err(err(OP))?
        else {
            tx.undo().await;
            return Err(ProviderError::permanent(OP, "Invalid lock token"));
        };
        let instance: String = get(&row, 0).map_err(err(OP))?;
        let inst = instance.as_str();

        tx.change(
            "DELETE FROM orchestrator_queue WHERE lock_token = ?",
            vals![lock_token],
        )
        .await
        .map_err(err(OP))?;

        if let (Some(name), Some(version)) = (
            &metadata.orchestration_name,
            &metadata.orchestration_version,
        ) {
            tx.change(
                r#"
                INSERT OR IGNORE INTO instances
                (instance_id, orchestration_name, orchestration_version, current_execution_id, parent_instance_id)
                VALUES (?, ?, ?, ?, ?)
                "#,
                vals![inst, name.as_str(), version.as_str(), exec_id, metadata.parent_instance_id.as_deref()],
            )
            .await
            .map_err(err(OP))?;
            tx.change(
                "UPDATE instances SET orchestration_name = ?, orchestration_version = ? WHERE instance_id = ?",
                vals![name.as_str(), version.as_str(), inst],
            )
            .await
            .map_err(err(OP))?;
        }

        tx.change(
            "INSERT OR IGNORE INTO executions (instance_id, execution_id, status) VALUES (?, ?, 'Running')",
            vals![inst, exec_id],
        )
        .await
        .map_err(err(OP))?;

        if let Some(v) = &metadata.pinned_duroxide_version {
            tx.change(
                r#"
                UPDATE executions
                SET duroxide_version_major = ?, duroxide_version_minor = ?, duroxide_version_patch = ?
                WHERE instance_id = ? AND execution_id = ?
                "#,
                vals![v.major as i64, v.minor as i64, v.patch as i64, inst, exec_id],
            )
            .await
            .map_err(err(OP))?;
        }

        tx.change(
            "UPDATE instances SET current_execution_id = MAX(current_execution_id, ?) WHERE instance_id = ?",
            vals![exec_id, inst],
        )
        .await
        .map_err(err(OP))?;

        append_history(&tx, OP, inst, execution_id, &history_delta).await?;

        if let Some(status) = &metadata.status {
            tx.change(
                r#"
                UPDATE executions
                SET status = ?, output = ?, completed_at = ?
                WHERE instance_id = ? AND execution_id = ?
                "#,
                vals![
                    status.as_str(),
                    metadata.output.as_deref(),
                    now_millis(),
                    inst,
                    exec_id
                ],
            )
            .await
            .map_err(err(OP))?;
        }

        let custom_status = history_delta.iter().rev().find_map(|e| match &e.kind {
            EventKind::CustomStatusUpdated { status } => Some(status.as_deref()),
            _ => None,
        });
        if let Some(status) = custom_status {
            tx.change(
                r#"
                UPDATE instances
                SET custom_status = ?, custom_status_version = custom_status_version + 1
                WHERE instance_id = ?
                "#,
                vals![status, inst],
            )
            .await
            .map_err(err(OP))?;
        }

        for event in &history_delta {
            match &event.kind {
                EventKind::KeyValueSet {
                    key,
                    value,
                    last_updated_at_ms,
                } => {
                    tx.change(
                        r#"
                        INSERT INTO kv_delta (instance_id, key, value, last_updated_at_ms)
                        VALUES (?, ?, ?, ?)
                        ON CONFLICT(instance_id, key)
                        DO UPDATE SET value = excluded.value, last_updated_at_ms = excluded.last_updated_at_ms
                        "#,
                        vals![inst, key.as_str(), value.as_str(), *last_updated_at_ms as i64],
                    )
                    .await
                    .map_err(err(OP))?;
                }
                EventKind::KeyValueCleared { key } => {
                    tx.change(
                        r#"
                        INSERT INTO kv_delta (instance_id, key, value, last_updated_at_ms)
                        VALUES (?, ?, NULL, ?)
                        ON CONFLICT(instance_id, key)
                        DO UPDATE SET value = NULL, last_updated_at_ms = excluded.last_updated_at_ms
                        "#,
                        vals![inst, key.as_str(), now_millis()],
                    )
                    .await
                    .map_err(err(OP))?;
                }
                EventKind::KeyValuesCleared => {
                    let now = now_millis();
                    tx.change(
                        "UPDATE kv_delta SET value = NULL, last_updated_at_ms = ? WHERE instance_id = ?",
                        vals![now, inst],
                    )
                    .await
                    .map_err(err(OP))?;
                    tx.change(
                        r#"
                        INSERT OR IGNORE INTO kv_delta (instance_id, key, value, last_updated_at_ms)
                        SELECT instance_id, key, NULL, ? FROM kv_store WHERE instance_id = ?
                        "#,
                        vals![now, inst],
                    )
                    .await
                    .map_err(err(OP))?;
                }
                _ => {}
            }
        }

        if matches!(
            metadata.status.as_deref(),
            Some("Completed" | "ContinuedAsNew" | "Failed")
        ) {
            tx.change(
                r#"
                INSERT INTO kv_store (instance_id, key, value, last_updated_at_ms)
                SELECT instance_id, key, value, last_updated_at_ms
                FROM kv_delta
                WHERE instance_id = ? AND value IS NOT NULL
                ON CONFLICT(instance_id, key)
                DO UPDATE SET value = excluded.value, last_updated_at_ms = excluded.last_updated_at_ms
                "#,
                vals![inst],
            )
            .await
            .map_err(err(OP))?;
            tx.change(
                r#"
                DELETE FROM kv_store
                WHERE instance_id = ?
                AND key IN (SELECT key FROM kv_delta WHERE instance_id = ? AND value IS NULL)
                "#,
                vals![inst, inst],
            )
            .await
            .map_err(err(OP))?;
            tx.change("DELETE FROM kv_delta WHERE instance_id = ?", vals![inst])
                .await
                .map_err(err(OP))?;
        }

        for item in &worker_items {
            tx.change(INSERT_WORKER, worker_row(OP, item)?)
                .await
                .map_err(err(OP))?;
        }

        if !cancelled_activities.is_empty() {
            let rows: Vec<String> = (0..cancelled_activities.len())
                .map(|i| format!("(?{}, ?{}, ?{})", i * 3 + 1, i * 3 + 2, i * 3 + 3))
                .collect();
            let sql = format!(
                "DELETE FROM worker_queue WHERE (instance_id, execution_id, activity_id) IN (VALUES {})",
                rows.join(", ")
            );
            let params: Vec<Value> = cancelled_activities
                .iter()
                .flat_map(|a| {
                    vals![
                        a.instance.as_str(),
                        a.execution_id as i64,
                        a.activity_id as i64
                    ]
                })
                .collect();
            tx.change(&sql, params).await.map_err(err(OP))?;
        }

        for item in &orchestrator_items {
            let Some(target) = target_instance(item) else {
                continue;
            };
            let visible_at = match item {
                WorkItem::TimerFired { fire_at_ms, .. } => *fire_at_ms as i64,
                _ => now_millis(),
            };
            tx.change(INSERT_ORCH, vals![target, json(OP, item)?, visible_at])
                .await
                .map_err(err(OP))?;
        }

        let valid = tx
            .row(
                "SELECT COUNT(*) FROM instance_locks WHERE instance_id = ? AND lock_token = ? AND locked_until > ?",
                vals![inst, lock_token, now_millis()],
            )
            .await
            .map_err(err(OP))?;
        if valid.is_none_or(|r| int(&r, 0) == 0) {
            tx.undo().await;
            return Err(ProviderError::permanent(OP, "Instance lock expired"));
        }
        tx.change(
            "DELETE FROM instance_locks WHERE instance_id = ? AND lock_token = ?",
            vals![inst, lock_token],
        )
        .await
        .map_err(err(OP))?;
        tx.commit().await.map_err(err(OP))
    }

    async fn read(&self, instance: &str) -> Res<Vec<Event>> {
        let execution_id = self.latest_execution_id(instance).await?;
        self.read_with_execution(instance, execution_id).await
    }

    async fn read_with_execution(&self, instance: &str, execution_id: u64) -> Res<Vec<Event>> {
        const OP: &str = "read_with_execution";
        let rows = self
            .database
            .rows(SELECT_HISTORY, vals![instance, execution_id as i64])
            .await
            .map_err(err(OP))?;
        decode_events(&rows).map_err(|e| ProviderError::permanent(OP, e))
    }

    async fn append_with_execution(
        &self,
        instance: &str,
        execution_id: u64,
        new_events: Vec<Event>,
    ) -> Res<()> {
        const OP: &str = "append_with_execution";
        let tx = self.database.write().await.map_err(err(OP))?;
        append_history(&tx, OP, instance, execution_id, &new_events).await?;
        tx.commit().await.map_err(err(OP))
    }

    async fn enqueue_for_worker(&self, item: WorkItem) -> Res<()> {
        const OP: &str = "enqueue_for_worker";
        self.database
            .change(INSERT_WORKER, worker_row(OP, &item)?)
            .await
            .map_err(err(OP))?;
        Ok(())
    }

    async fn enqueue_for_orchestrator(&self, item: WorkItem, delay: Option<Duration>) -> Res<()> {
        const OP: &str = "enqueue_for_orchestrator";
        let Some(target) = target_instance(&item) else {
            return Err(ProviderError::permanent(OP, "Invalid work item type"));
        };
        let visible_at = timestamp_after(delay.unwrap_or_default());
        self.database
            .change(INSERT_ORCH, vals![target, json(OP, &item)?, visible_at])
            .await
            .map_err(err(OP))?;
        Ok(())
    }

    async fn fetch_work_item(
        &self,
        lock_timeout: Duration,
        _poll_timeout: Duration,
        session: Option<&SessionFetchConfig>,
        tag_filter: &TagFilter,
    ) -> Res<Option<(WorkItem, String, u32)>> {
        const OP: &str = "fetch_work_item";
        let mut tags: Vec<&str> = match tag_filter {
            TagFilter::None => return Ok(None),
            TagFilter::Tags(set) | TagFilter::DefaultAnd(set) => {
                set.iter().map(String::as_str).collect()
            }
            _ => vec![],
        };
        tags.sort_unstable();
        if !self.waits("worker_queue", OP).await? {
            return Ok(None);
        }

        let tx = self.database.write().await.map_err(err(OP))?;
        let token = lock_token();
        let locked_until = timestamp_after(lock_timeout);
        let now = now_millis();

        let (sql, mut params) = if let Some(config) = session {
            let sql = format!(
                r#"
                SELECT q.id, q.work_item, q.attempt_count, q.session_id
                FROM worker_queue q
                LEFT JOIN workflow_sessions s ON s.session_id = q.session_id AND s.locked_until > ?1
                WHERE q.visible_at <= ?1
                  AND (q.lock_token IS NULL OR q.locked_until <= ?1)
                  AND (
                    q.session_id IS NULL
                    OR s.worker_id = ?2
                    OR s.session_id IS NULL
                  )
                  AND ({})
                ORDER BY q.visible_at, q.id
                LIMIT 1
                "#,
                tag_clause(tag_filter, 3)
            );
            (sql, vals![now, config.owner_id.as_str()])
        } else {
            let sql = format!(
                r#"
                SELECT q.id, q.work_item, q.attempt_count, q.session_id FROM worker_queue q
                WHERE q.visible_at <= ?1
                  AND (q.lock_token IS NULL OR q.locked_until <= ?1)
                  AND q.session_id IS NULL
                  AND ({})
                ORDER BY q.visible_at, q.id
                LIMIT 1
                "#,
                tag_clause(tag_filter, 2)
            );
            (sql, vals![now])
        };
        params.extend(tags.into_iter().map(Value::from));

        let Some(row) = tx.row(&sql, params).await.map_err(err(OP))? else {
            tx.undo().await;
            return Ok(None);
        };
        let id: i64 = get(&row, 0).map_err(err(OP))?;
        let work_item: String = get(&row, 1).map_err(err(OP))?;
        let attempts = int(&row, 2) as u32 + 1;
        let session_id: Option<String> = get(&row, 3).map_err(err(OP))?;

        tx.change(
            r#"
            UPDATE worker_queue
            SET lock_token = ?1, locked_until = ?2, attempt_count = attempt_count + 1
            WHERE id = ?3
            "#,
            vals![token.as_str(), locked_until, id],
        )
        .await
        .map_err(err(OP))?;

        if let (Some(sid), Some(config)) = (session_id, session) {
            let claimed = tx
                .change(
                    r#"
                    INSERT INTO workflow_sessions (session_id, worker_id, locked_until, last_activity_at)
                    VALUES (?1, ?2, ?3, ?4)
                    ON CONFLICT (session_id) DO UPDATE
                    SET worker_id = ?2,
                        locked_until = ?3,
                        last_activity_at = ?4
                    WHERE workflow_sessions.locked_until <= ?4 OR workflow_sessions.worker_id = ?2
                    "#,
                    vals![sid, config.owner_id.as_str(), now + config.lock_timeout.as_millis() as i64, now],
                )
                .await
                .map_err(err(OP))?;
            if claimed == 0 {
                tx.undo().await;
                return Ok(None);
            }
        }

        let work_item = serde_json::from_str(&work_item)
            .map_err(|e| ProviderError::permanent(OP, format!("Deserialization error: {e}")))?;
        tx.commit().await.map_err(err(OP))?;
        Ok(Some((work_item, token, attempts)))
    }

    async fn ack_work_item(&self, token: &str, completion: Option<WorkItem>) -> Res<()> {
        const OP: &str = "ack_work_item";
        let completion = match &completion {
            None => None,
            Some(
                c @ (WorkItem::ActivityCompleted { instance, .. }
                | WorkItem::ActivityFailed { instance, .. }),
            ) => Some((instance.as_str(), json(OP, c)?)),
            Some(_) => {
                return Err(ProviderError::permanent(
                    OP,
                    "Invalid completion type for worker ack",
                ));
            }
        };
        let tx = self.database.write().await.map_err(err(OP))?;
        let now = now_millis();
        let Some(row) = tx
            .row(
                "DELETE FROM worker_queue WHERE lock_token = ? AND locked_until > ? RETURNING session_id",
                vals![token, now],
            )
            .await
            .map_err(err(OP))?
        else {
            tx.undo().await;
            return Err(ProviderError::permanent(
                OP,
                "Activity was cancelled or lock expired (worker queue row not found or lock invalid)",
            ));
        };
        if let Some(sid) = get::<Option<String>>(&row, 0).map_err(err(OP))? {
            tx.change(TOUCH_SESSION, vals![now, sid])
                .await
                .map_err(err(OP))?;
        }
        if let Some((instance, work_item)) = completion {
            tx.change(INSERT_ORCH, vals![instance, work_item, now_millis()])
                .await
                .map_err(err(OP))?;
        }
        tx.commit().await.map_err(err(OP))
    }

    async fn renew_work_item_lock(&self, token: &str, extend_for: Duration) -> Res<()> {
        const OP: &str = "renew_work_item_lock";
        let now = now_millis();
        let row = self
            .database
            .row(
                r#"
                UPDATE worker_queue
                SET locked_until = ?1
                WHERE lock_token = ?2
                  AND locked_until > ?3
                RETURNING session_id
                "#,
                vals![timestamp_after(extend_for), token, now],
            )
            .await
            .map_err(err(OP))?
            .ok_or_else(|| {
                ProviderError::permanent(
                    OP,
                    "Lock renewal failed - activity was cancelled or lock expired",
                )
            })?;
        if let Some(sid) = get::<Option<String>>(&row, 0).map_err(err(OP))? {
            // Best effort, as upstream: the renewal itself has succeeded.
            self.database
                .change(TOUCH_SESSION, vals![now, sid])
                .await
                .ok();
        }
        Ok(())
    }

    async fn abandon_work_item(
        &self,
        token: &str,
        delay: Option<Duration>,
        ignore_attempt: bool,
    ) -> Res<()> {
        const OP: &str = "abandon_work_item";
        let sql = if ignore_attempt {
            r#"
            UPDATE worker_queue
            SET lock_token = NULL, locked_until = NULL, visible_at = ?1,
                attempt_count = MAX(0, attempt_count - 1)
            WHERE lock_token = ?2
            "#
        } else {
            r#"
            UPDATE worker_queue
            SET lock_token = NULL, locked_until = NULL, visible_at = ?1
            WHERE lock_token = ?2
            "#
        };
        let visible_at = timestamp_after(delay.unwrap_or_default());
        match self
            .database
            .change(sql, vals![visible_at, token])
            .await
            .map_err(err(OP))?
        {
            0 => Err(ProviderError::permanent(
                OP,
                "Invalid lock token or already acked",
            )),
            _ => Ok(()),
        }
    }

    async fn renew_orchestration_item_lock(&self, token: &str, extend_for: Duration) -> Res<()> {
        const OP: &str = "renew_orchestration_item_lock";
        let sql = "UPDATE instance_locks SET locked_until = ?1 WHERE lock_token = ?2 AND locked_until > ?3";
        let params = vals![timestamp_after(extend_for), token, now_millis()];
        match self.database.change(sql, params).await.map_err(err(OP))? {
            0 => Err(ProviderError::permanent(
                OP,
                "Lock token invalid, expired, or already acked",
            )),
            _ => Ok(()),
        }
    }

    async fn abandon_orchestration_item(
        &self,
        token: &str,
        delay: Option<Duration>,
        ignore_attempt: bool,
    ) -> Res<()> {
        const OP: &str = "abandon_orchestration_item";
        let tx = self.database.write().await.map_err(err(OP))?;
        let removed = tx
            .change(
                "DELETE FROM instance_locks WHERE lock_token = ?",
                vals![token],
            )
            .await
            .map_err(err(OP))?;
        if removed == 0 {
            tx.undo().await;
            return Err(ProviderError::permanent(OP, "Invalid lock token"));
        }
        if ignore_attempt {
            tx.change(
                "UPDATE orchestrator_queue SET attempt_count = MAX(0, attempt_count - 1) WHERE lock_token = ?",
                vals![token],
            )
            .await
            .map_err(err(OP))?;
        }
        if let Some(delay) = delay {
            tx.change(
                "UPDATE orchestrator_queue SET visible_at = ? WHERE lock_token = ?",
                vals![timestamp_after(delay), token],
            )
            .await
            .map_err(err(OP))?;
        }
        tx.commit().await.map_err(err(OP))
    }

    async fn renew_session_lock(
        &self,
        owner_ids: &[&str],
        extend_for: Duration,
        idle_timeout: Duration,
    ) -> Res<usize> {
        const OP: &str = "renew_session_lock";
        if owner_ids.is_empty() {
            return Ok(0);
        }
        let now = now_millis();
        let owners: Vec<String> = (0..owner_ids.len())
            .map(|i| format!("?{}", i + 3))
            .collect();
        let sql = format!(
            "UPDATE workflow_sessions SET locked_until = ?1 \
             WHERE worker_id IN ({}) AND locked_until > ?2 AND last_activity_at > ?{}",
            owners.join(", "),
            owner_ids.len() + 3
        );
        let mut params = vals![now + extend_for.as_millis() as i64, now];
        params.extend(owner_ids.iter().map(|o| Value::from(*o)));
        params.push(Value::from(now - idle_timeout.as_millis() as i64));
        Ok(self.database.change(&sql, params).await.map_err(err(OP))? as usize)
    }

    async fn cleanup_orphaned_sessions(&self, _idle_timeout: Duration) -> Res<usize> {
        let sql = r#"
            DELETE FROM workflow_sessions
            WHERE locked_until < ?1
              AND NOT EXISTS (
                  SELECT 1 FROM worker_queue WHERE worker_queue.session_id = workflow_sessions.session_id
              )
            "#;
        Ok(self
            .database
            .change(sql, vals![now_millis()])
            .await
            .map_err(err("cleanup_orphaned_sessions"))? as usize)
    }

    fn as_management_capability(&self) -> Option<&dyn ProviderAdmin> {
        Some(self)
    }

    async fn get_custom_status(
        &self,
        instance: &str,
        last_seen: u64,
    ) -> Res<Option<(Option<String>, u64)>> {
        let row = self
            .database
            .row(
                r#"
                SELECT custom_status, custom_status_version
                FROM instances
                WHERE instance_id = ? AND custom_status_version > ?
                "#,
                vals![instance, last_seen as i64],
            )
            .await
            .map_err(err("get_custom_status"))?;
        Ok(row.map(|r| (get(&r, 0).ok().flatten(), int(&r, 1) as u64)))
    }

    async fn get_kv_value(&self, instance: &str, key: &str) -> Res<Option<String>> {
        const OP: &str = "get_kv_value";
        for table in ["kv_delta", "kv_store"] {
            let sql = format!("SELECT value FROM {table} WHERE instance_id = ? AND key = ?");
            if let Some(row) = self
                .database
                .row(&sql, vals![instance, key])
                .await
                .map_err(err(OP))?
            {
                return get(&row, 0).map_err(err(OP)); // NULL in kv_delta is a tombstone
            }
        }
        Ok(None)
    }

    async fn get_kv_all_values(&self, instance: &str) -> Res<HashMap<String, String>> {
        const OP: &str = "get_kv_all_values";
        let mut map = HashMap::new();
        for table in ["kv_store", "kv_delta"] {
            let sql = format!("SELECT key, value FROM {table} WHERE instance_id = ?");
            for row in self
                .database
                .rows(&sql, vals![instance])
                .await
                .map_err(err(OP))?
            {
                match get::<Option<String>>(&row, 1).map_err(err(OP))? {
                    Some(value) => map.insert(text(&row, 0), value),
                    None => map.remove(&text(&row, 0)),
                };
            }
        }
        Ok(map)
    }

    async fn get_instance_stats(&self, instance: &str) -> Res<Option<SystemStats>> {
        const OP: &str = "get_instance_stats";
        let current = self
            .database
            .row(
                "SELECT current_execution_id FROM instances WHERE instance_id = ?",
                vals![instance],
            )
            .await
            .map_err(err(OP))?;
        let Some(exec_id) = current.map(|r| int(&r, 0)) else {
            return Ok(None);
        };

        let history = self
            .database
            .rows(
                "SELECT COUNT(*) as cnt, COALESCE(SUM(LENGTH(event_data)), 0) as size_bytes \
                 FROM history WHERE instance_id = ? AND execution_id = ?",
                vals![instance, exec_id],
            )
            .await
            .map_err(err(OP))?;
        let kv = self
            .database
            .rows(
                "SELECT COUNT(*) as cnt, COALESCE(SUM(LENGTH(value)), 0) as size_bytes \
                 FROM ( \
                     SELECT COALESCE(d.key, s.key) AS key, \
                            CASE WHEN d.key IS NOT NULL THEN d.value ELSE s.value END AS value \
                     FROM kv_store s \
                     LEFT JOIN kv_delta d ON s.instance_id = d.instance_id AND s.key = d.key \
                     WHERE s.instance_id = ? \
                     UNION \
                     SELECT d.key, d.value \
                     FROM kv_delta d \
                     LEFT JOIN kv_store s ON d.instance_id = s.instance_id AND d.key = s.key \
                     WHERE d.instance_id = ? AND s.key IS NULL \
                 ) merged WHERE value IS NOT NULL",
                vals![instance, instance],
            )
            .await
            .map_err(err(OP))?;
        let first = self
            .database
            .row(
                "SELECT event_data FROM history WHERE instance_id = ? AND execution_id = ? AND event_id = 1",
                vals![instance, exec_id],
            )
            .await
            .map_err(err(OP))?;
        let queue_pending_count = match first {
            Some(row) => {
                let event: Event = serde_json::from_str(&text(&row, 0)).map_err(|e| {
                    ProviderError::permanent(
                        OP,
                        format!("Failed to deserialize OrchestrationStarted event: {e}"),
                    )
                })?;
                match event.kind {
                    EventKind::OrchestrationStarted {
                        carry_forward_events: Some(events),
                        ..
                    } => events.len() as u64,
                    _ => 0,
                }
            }
            None => 0,
        };
        Ok(Some(SystemStats {
            history_event_count: int(&history[0], 0) as u64,
            history_size_bytes: int(&history[0], 1) as u64,
            queue_pending_count,
            kv_user_key_count: int(&kv[0], 0) as u64,
            kv_total_value_bytes: int(&kv[0], 1) as u64,
        }))
    }
}

#[async_trait::async_trait]
impl ProviderAdmin for WorkflowStore {
    async fn list_instances(&self) -> Res<Vec<String>> {
        let sql = "SELECT instance_id FROM instances ORDER BY created_at DESC";
        let rows = self
            .database
            .rows(sql, ())
            .await
            .map_err(err("list_instances"))?;
        Ok(rows.iter().map(|r| text(r, 0)).collect())
    }

    async fn list_instances_by_status(&self, status: &str) -> Res<Vec<String>> {
        let sql = r#"
            SELECT i.instance_id
            FROM instances i
            JOIN executions e ON i.instance_id = e.instance_id AND i.current_execution_id = e.execution_id
            WHERE e.status = ?
            ORDER BY i.created_at DESC
            "#;
        let rows = self
            .database
            .rows(sql, vals![status])
            .await
            .map_err(err("list_instances_by_status"))?;
        Ok(rows.iter().map(|r| text(r, 0)).collect())
    }

    async fn list_executions(&self, instance: &str) -> Res<Vec<u64>> {
        let sql = "SELECT execution_id FROM executions WHERE instance_id = ? ORDER BY execution_id";
        let rows = self
            .database
            .rows(sql, vals![instance])
            .await
            .map_err(err("list_executions"))?;
        Ok(rows.iter().map(|r| int(r, 0) as u64).collect())
    }

    async fn read_history_with_execution_id(
        &self,
        instance: &str,
        execution_id: u64,
    ) -> Res<Vec<Event>> {
        self.read_with_execution(instance, execution_id).await
    }

    async fn read_history(&self, instance: &str) -> Res<Vec<Event>> {
        self.read(instance).await
    }

    async fn latest_execution_id(&self, instance: &str) -> Res<u64> {
        let row = self
            .database
            .row(LATEST_EXECUTION, vals![instance])
            .await
            .map_err(err("latest_execution_id"))?;
        Ok(row.map_or(1, |r| int(&r, 0) as u64))
    }

    async fn get_instance_info(&self, instance: &str) -> Res<InstanceInfo> {
        const OP: &str = "get_instance_info";
        let row = self
            .database
            .row(
                r#"
                SELECT
                    i.instance_id,
                    i.orchestration_name,
                    i.orchestration_version,
                    i.current_execution_id,
                    i.created_at,
                    i.updated_at,
                    i.parent_instance_id,
                    e.status,
                    e.output
                FROM instances i
                LEFT JOIN executions e ON i.instance_id = e.instance_id AND i.current_execution_id = e.execution_id
                WHERE i.instance_id = ?
                "#,
                vals![instance],
            )
            .await
            .map_err(err(OP))?
            .ok_or_else(|| ProviderError::permanent(OP, format!("Instance {instance} not found")))?;
        Ok(InstanceInfo {
            instance_id: get(&row, 0).map_err(err(OP))?,
            orchestration_name: get(&row, 1).map_err(err(OP))?,
            orchestration_version: get(&row, 2).unwrap_or_else(|_| "unknown".into()),
            current_execution_id: get(&row, 3).unwrap_or(1i64) as u64,
            // Stored as CURRENT_TIMESTAMP text but read as an integer, so 0, exactly as upstream.
            created_at: int(&row, 4) as u64,
            updated_at: int(&row, 5) as u64,
            parent_instance_id: get(&row, 6).ok().flatten(),
            status: get(&row, 7).unwrap_or_else(|_| "Unknown".into()),
            output: get(&row, 8).ok().flatten(),
        })
    }

    async fn get_execution_info(&self, instance: &str, execution_id: u64) -> Res<ExecutionInfo> {
        const OP: &str = "get_execution_info";
        let row = self
            .database
            .row(
                r#"
                SELECT
                    e.execution_id,
                    e.status,
                    e.output,
                    e.started_at,
                    e.completed_at,
                    COUNT(h.event_id) as event_count
                FROM executions e
                LEFT JOIN history h ON e.instance_id = h.instance_id AND e.execution_id = h.execution_id
                WHERE e.instance_id = ? AND e.execution_id = ?
                GROUP BY e.execution_id
                "#,
                vals![instance, execution_id as i64],
            )
            .await
            .map_err(err(OP))?
            .ok_or_else(|| {
                ProviderError::permanent(OP, format!("Execution {execution_id} not found for instance {instance}"))
            })?;
        Ok(ExecutionInfo {
            execution_id: get::<i64>(&row, 0).map_err(err(OP))? as u64,
            status: get(&row, 1).map_err(err(OP))?,
            output: get(&row, 2).ok().flatten(),
            started_at: int(&row, 3) as u64,
            completed_at: get::<Option<i64>>(&row, 4).ok().flatten().map(|t| t as u64),
            event_count: int(&row, 5) as usize,
        })
    }

    async fn get_system_metrics(&self) -> Res<SystemMetrics> {
        const OP: &str = "get_system_metrics";
        let rows = self
            .database
            .rows(
                r#"
                SELECT
                    COUNT(*) as total_instances,
                    SUM(CASE WHEN e.status = 'Running' THEN 1 ELSE 0 END) as running_instances,
                    SUM(CASE WHEN e.status = 'Completed' THEN 1 ELSE 0 END) as completed_instances,
                    SUM(CASE WHEN e.status = 'Failed' THEN 1 ELSE 0 END) as failed_instances
                FROM instances i
                LEFT JOIN executions e ON i.instance_id = e.instance_id AND i.current_execution_id = e.execution_id
                "#,
                (),
            )
            .await
            .map_err(err(OP))?;
        let executions = self
            .database
            .rows("SELECT COUNT(*) FROM executions", ())
            .await
            .map_err(err(OP))?;
        let events = self
            .database
            .rows("SELECT COUNT(*) FROM history", ())
            .await
            .map_err(err(OP))?;
        Ok(SystemMetrics {
            total_instances: int(&rows[0], 0) as u64,
            running_instances: int(&rows[0], 1) as u64,
            completed_instances: int(&rows[0], 2) as u64,
            failed_instances: int(&rows[0], 3) as u64,
            total_executions: int(&executions[0], 0) as u64,
            total_events: int(&events[0], 0) as u64,
        })
    }

    async fn get_queue_depths(&self) -> Res<QueueDepths> {
        let mut depths = [0usize; 2];
        for (depth, table) in depths
            .iter_mut()
            .zip(["orchestrator_queue", "worker_queue"])
        {
            let sql = format!("SELECT COUNT(*) FROM {table} WHERE lock_token IS NULL");
            let rows = self
                .database
                .rows(&sql, ())
                .await
                .map_err(err("get_queue_depths"))?;
            *depth = int(&rows[0], 0) as usize;
        }
        Ok(QueueDepths {
            orchestrator_queue: depths[0],
            worker_queue: depths[1],
            timer_queue: 0,
        })
    }

    async fn list_children(&self, instance_id: &str) -> Res<Vec<String>> {
        let sql = "SELECT instance_id FROM instances WHERE parent_instance_id = ?";
        let rows = self
            .database
            .rows(sql, vals![instance_id])
            .await
            .map_err(err("list_children"))?;
        Ok(rows.iter().map(|r| text(r, 0)).collect())
    }

    async fn get_parent_id(&self, instance_id: &str) -> Res<Option<String>> {
        const OP: &str = "get_parent_id";
        let sql = "SELECT parent_instance_id FROM instances WHERE instance_id = ?";
        self.database
            .row(sql, vals![instance_id])
            .await
            .map_err(err(OP))?
            .map(|r| get(&r, 0).ok().flatten())
            .ok_or_else(|| {
                ProviderError::permanent(OP, format!("Instance {instance_id} not found"))
            })
    }

    async fn delete_instances_atomic(
        &self,
        list: &[String],
        force: bool,
    ) -> Res<DeleteInstanceResult> {
        const OP: &str = "delete_instances_atomic";
        if list.is_empty() {
            return Ok(DeleteInstanceResult::default());
        }
        let marks = marks(list.len());

        if !force {
            let sql = format!(
                r#"
                SELECT i.instance_id, e.status
                FROM instances i
                LEFT JOIN executions e ON i.instance_id = e.instance_id AND i.current_execution_id = e.execution_id
                WHERE i.instance_id IN ({marks})
                "#
            );
            for row in self.database.rows(&sql, ids(list)).await.map_err(err(OP))? {
                if text(&row, 1) == "Running" {
                    return Err(ProviderError::permanent(
                        OP,
                        format!(
                            "Instance {} is still running. Use force=true to delete anyway, or cancel first.",
                            text(&row, 0)
                        ),
                    ));
                }
            }
        }

        let tx = self.database.write().await.map_err(err(OP))?;
        let sql = format!(
            r#"
            SELECT instance_id, parent_instance_id FROM instances
            WHERE parent_instance_id IN ({marks})
              AND instance_id NOT IN ({marks})
            LIMIT 1
            "#
        );
        let twice: Vec<Value> = ids(list).into_iter().chain(ids(list)).collect();
        if let Some(row) = tx.row(&sql, twice).await.map_err(err(OP))? {
            tx.undo().await;
            return Err(ProviderError::permanent(
                OP,
                format!(
                    "Cannot delete: instance {} has child {} that was created after tree traversal. \
                     Re-fetch the tree and retry.",
                    text(&row, 1),
                    text(&row, 0)
                ),
            ));
        }

        // Upstream counts rows before deleting them; the change count of the DELETE says the same.
        let mut deleted = [0u64; 8];
        let tables = [
            "history",
            "executions",
            "orchestrator_queue",
            "worker_queue",
            "instance_locks",
            "kv_store",
            "kv_delta",
            "instances",
        ];
        for (n, table) in deleted.iter_mut().zip(tables) {
            let sql = format!("DELETE FROM {table} WHERE instance_id IN ({marks})");
            *n = tx.change(&sql, ids(list)).await.map_err(err(OP))?;
        }
        tx.commit().await.map_err(err(OP))?;
        Ok(DeleteInstanceResult {
            instances_deleted: list.len() as u64,
            executions_deleted: deleted[1],
            events_deleted: deleted[0],
            queue_messages_deleted: deleted[2] + deleted[3],
        })
    }

    async fn delete_instance_bulk(&self, filter: InstanceFilter) -> Res<DeleteInstanceResult> {
        let mut result = DeleteInstanceResult::default();
        let where_ = "i.parent_instance_id IS NULL AND e.status IN ('Completed', 'Failed', 'ContinuedAsNew')";
        for id in self
            .matching(where_, &filter, "delete_instance_bulk")
            .await?
        {
            let tree = self.get_instance_tree(&id).await?;
            let one = self.delete_instances_atomic(&tree.all_ids, true).await?;
            result.executions_deleted += one.executions_deleted;
            result.events_deleted += one.events_deleted;
            result.queue_messages_deleted += one.queue_messages_deleted;
            result.instances_deleted += tree.all_ids.len() as u64;
        }
        Ok(result)
    }

    async fn prune_executions(&self, instance_id: &str, options: PruneOptions) -> Res<PruneResult> {
        const OP: &str = "prune_executions";
        let current = self
            .database
            .row(
                "SELECT current_execution_id FROM instances WHERE instance_id = ?",
                vals![instance_id],
            )
            .await
            .map_err(err(OP))?
            .ok_or_else(|| {
                ProviderError::permanent(OP, format!("Instance {instance_id} not found"))
            })?;

        let mut sql = String::from(
            "SELECT execution_id FROM executions WHERE instance_id = ? AND execution_id != ? AND status != 'Running'",
        );
        let mut params = vals![instance_id, int(&current, 0)];
        if let Some(keep) = options.keep_last {
            sql.push_str(&format!(
                " AND execution_id NOT IN (SELECT execution_id FROM executions WHERE instance_id = ? ORDER BY execution_id DESC LIMIT {keep})"
            ));
            params.push(instance_id.into());
        }
        if let Some(before) = options.completed_before {
            sql.push_str(" AND completed_at < ?");
            params.push((before as i64).into());
        }
        let rows = self.database.rows(&sql, params).await.map_err(err(OP))?;

        let mut result = PruneResult {
            instances_processed: 1,
            ..Default::default()
        };
        if rows.is_empty() {
            return Ok(result);
        }
        let tx = self.database.write().await.map_err(err(OP))?;
        for row in &rows {
            for (table, n) in [
                ("history", &mut result.events_deleted),
                ("executions", &mut result.executions_deleted),
            ] {
                let sql = format!("DELETE FROM {table} WHERE instance_id = ? AND execution_id = ?");
                *n += tx
                    .change(&sql, vals![instance_id, int(row, 0)])
                    .await
                    .map_err(err(OP))?;
            }
        }
        tx.commit().await.map_err(err(OP))?;
        Ok(result)
    }

    async fn prune_executions_bulk(
        &self,
        filter: InstanceFilter,
        options: PruneOptions,
    ) -> Res<PruneResult> {
        let mut result = PruneResult::default();
        for id in self
            .matching("1=1", &filter, "prune_executions_bulk")
            .await?
        {
            let one = self.prune_executions(&id, options.clone()).await?;
            result.instances_processed += one.instances_processed;
            result.executions_deleted += one.executions_deleted;
            result.events_deleted += one.events_deleted;
        }
        Ok(result)
    }
}

impl WorkflowStore {
    async fn matching(
        &self,
        where_: &str,
        filter: &InstanceFilter,
        op: &'static str,
    ) -> Res<Vec<String>> {
        let mut sql = format!(
            r#"
            SELECT i.instance_id
            FROM instances i
            LEFT JOIN executions e ON i.instance_id = e.instance_id AND i.current_execution_id = e.execution_id
            WHERE {where_}
            "#
        );
        let mut params = vec![];
        if let Some(list) = &filter.instance_ids {
            if list.is_empty() {
                return Ok(vec![]);
            }
            sql.push_str(&format!(" AND i.instance_id IN ({})", marks(list.len())));
            params.extend(ids(list));
        }
        if let Some(before) = filter.completed_before {
            sql.push_str(" AND e.completed_at < ?");
            params.push((before as i64).into());
        }
        sql.push_str(&format!(
            " LIMIT {}",
            filter.limit.unwrap_or(DEFAULT_BULK_OPERATION_LIMIT)
        ));
        let rows = self.database.rows(&sql, params).await.map_err(err(op))?;
        Ok(rows.iter().map(|r| text(r, 0)).collect())
    }
}
