//! The tables of one folder, and queries that only read them.
//!
//! The folder is a Lance directory catalog of version 2: the table `__manifest` in it is the
//! list of its tables, and says for each name in which folder it lies. A folder that is not
//! on the list is no table. Whoever may ask a query can send any SQL, so a query sees only
//! tables that it was given, and cannot write anywhere. `Limits` says how far its time and
//! memory are limited.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use datafusion::arrow::array::{
    Array, ArrayRef, AsArray, Float64Array, RecordBatch, RecordBatchIterator, StringArray,
    UInt32Array,
};
use datafusion::arrow::compute::{cast, concat_batches};
use datafusion::arrow::datatypes::{DataType, Field, Float64Type, Int64Type, Schema, UInt32Type};
use datafusion::arrow::util::display::{ArrayFormatter, FormatOptions};
use datafusion::catalog::{CatalogProvider, MemoryCatalogProvider, SchemaProvider, TableProvider};
use datafusion::error::DataFusionError;
use datafusion::execution::SendableRecordBatchStream;
use datafusion::execution::context::SQLOptions;
use datafusion::execution::disk_manager::{DiskManagerBuilder, DiskManagerMode};
use datafusion::execution::runtime_env::{RuntimeEnv, RuntimeEnvBuilder};
use datafusion::prelude::{SessionConfig, SessionContext};
use futures::TryStreamExt;
use lance::Dataset;
use lance::datafusion::LanceTableProvider;
use lance::dataset::builder::DatasetBuilder;
use lance::dataset::cleanup::CleanupPolicyBuilder;
use lance::dataset::{WriteMode, WriteParams};
use lance::io::{ObjectStoreParams, StorageOptionsAccessor};
use lance_namespace::models::{
    DeregisterTableRequest, DescribeTableRequest, ListTablesRequest, RegisterTableRequest,
};
use lance_namespace::{LanceNamespace, NamespaceError};
use lance_namespace_impls::DirectoryNamespaceBuilder;
use tokio::runtime::{Builder, Runtime};
use tokio::sync::Mutex;
use tokio::task::JoinSet;

use crate::error::AnalyticsInfraError;

/// Queries have threads of their own, so that one which computes for long does not hold up
/// the pages. DataFusion walks through an expression by recursion, and one as long as a
/// query may be needs far more than the usual 2 MiB of stack. Without them it would end the
/// whole program.
static QUERIES: LazyLock<std::io::Result<Runtime>> = LazyLock::new(|| {
    Builder::new_multi_thread()
        .thread_name("query")
        .worker_threads(4)
        .thread_stack_size(STACK)
        .enable_all()
        .build()
});

/// Only what is used of it becomes memory. The longest sum that fits into a query needs more
/// than 128 MiB in a debug build.
const STACK: usize = 512 * 1024 * 1024;

/// The schema in which a query finds the tables. It is the default, so it can be left out.
const SCHEMA: &str = "data";

/// Where a query ends if it does not end by itself.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub time: Duration,
    /// For all queries together, in bytes: what sorting, grouping and joining hold. One call
    /// of a function is not counted, and `repeat('x', 1000000000)` takes what it needs.
    pub memory: usize,
    /// Of an answer that is handed out. Counting has no such limit.
    pub rows: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            time: Duration::from_secs(60),
            memory: 1 << 30,
            rows: 10_000,
        }
    }
}

/// The list of the tables, in their folder.
const LIST: &str = "__manifest";

/// Every new table writes the list anew, and Lance leaves the old ones there. After so many
/// of them all but the last few are removed.
const OLD_LISTS: u64 = 100;
/// Somebody can still be reading one of these.
const KEPT_LISTS: usize = 20;

/// In the folder of every table, the list among them: the files that say what is in each of its
/// versions. A new one is what makes a write count.
const VERSIONS: &str = "_versions";

/// What a table has to say of itself.
type Meant = dyn Fn(&HashMap<String, String>) -> bool + Send + Sync;

/// Where a query finds a table.
#[derive(Clone)]
pub struct Named {
    /// The name that it has in the folder.
    pub table: String,
    pub version: u64,
    /// Whether it is the one that is meant, by what it says of itself. It is looked at whenever the
    /// table is opened, because somebody can have put another one in its place.
    pub is_meant: Arc<Meant>,
}

impl Named {
    /// One that was looked at already.
    #[must_use]
    pub fn known(table: String, version: u64) -> Self {
        Self {
            table,
            version,
            is_meant: Arc::new(|_| true),
        }
    }
}

impl fmt::Debug for Named {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} in version {}", self.table, self.version)
    }
}

/// What queries may read, see [`Tables::only`].
#[derive(Clone, Debug)]
pub struct Readable {
    tables: Tables,
    named: Arc<HashMap<String, Named>>,
}

/// One query on them, see [`Readable::called`].
#[derive(Debug)]
pub struct Asking<'a> {
    of: &'a Readable,
    word: &'static str,
}

/// An answer: the names of its columns, and its rows.
#[derive(Debug, Clone, PartialEq)]
pub struct Rows {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<serde_json::Value>>,
}

/// A table that is there, with what is said about it and about each of its columns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub version: u64,
    pub about: HashMap<String, String>,
    pub columns: Vec<(String, HashMap<String, String>)>,
}

/// A column of a table that is made, with what is to be said about it, such as its unit.
#[derive(Debug, Clone)]
pub struct NewColumn {
    pub name: String,
    pub about: HashMap<String, String>,
    pub values: Values,
}

#[derive(Debug, Clone)]
pub enum Values {
    Whole(Vec<u32>),
    Decimal(Vec<Option<f64>>),
    Text(Vec<Option<String>>),
}

impl Values {
    /// How many rows it goes through, missing values included.
    #[must_use]
    pub fn rows(&self) -> usize {
        match self {
            Self::Whole(values) => values.len(),
            Self::Decimal(values) => values.len(),
            Self::Text(values) => values.len(),
        }
    }
}

/// How rows become the columns of a table. This belongs to the type of the row, so whoever stores
/// rows that were judged cannot give other values with them.
pub trait Stored: Sized {
    /// Where the values of the column of this name come from.
    fn column(name: &str) -> Option<Take<Self>>;
}

/// What a column takes from each row.
#[derive(Debug)]
pub enum Take<Row> {
    Whole(fn(&Row) -> u32),
    Decimal(fn(&Row) -> Option<f64>),
    Text(fn(&Row) -> Option<String>),
}

impl<Row> Take<Row> {
    #[must_use]
    pub fn from(&self, rows: &[Row]) -> Values {
        match self {
            Self::Whole(of) => Values::Whole(rows.iter().map(of).collect()),
            Self::Decimal(of) => Values::Decimal(rows.iter().map(of).collect()),
            Self::Text(of) => Values::Text(rows.iter().map(of).collect()),
        }
    }
}

#[derive(Clone)]
pub struct Tables {
    path: PathBuf,
    folder: Arc<dyn LanceNamespace>,
    /// Whoever takes a name off the list holds this, so that he takes off none that somebody
    /// else has given meanwhile.
    taking_off: Arc<Mutex<()>>,
    runtime: Arc<RuntimeEnv>,
    limits: Limits,
}

impl fmt::Debug for Tables {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Tables")
            .field("path", &self.path)
            .field("limits", &self.limits)
            .finish_non_exhaustive()
    }
}

/// The folder of a table that is being written. It goes away unless it is whole.
struct Unfinished(Option<PathBuf>);

impl Unfinished {
    fn stays(mut self) {
        self.0 = None;
    }
}

impl Drop for Unfinished {
    fn drop(&mut self) {
        if let Some(path) = &self.0 {
            let _ = std::fs::remove_dir_all(path);
        }
    }
}

impl Tables {
    /// Opens a folder that exists. It writes into it only where an earlier version of ironstar
    /// has left tables that are not on the list: those get on it, and stay where they are.
    ///
    /// # Errors
    ///
    /// When there is no such folder, or its list cannot be read or written.
    pub async fn open(folder: &Path, limits: Limits) -> Result<Self, AnalyticsInfraError> {
        let path = folder
            .canonicalize()
            .map_err(|e| AnalyticsInfraError::analytics(format!("{}: {e}", folder.display())))?;
        let runtime = RuntimeEnvBuilder::new()
            .with_memory_limit(limits.memory, 1.0)
            // What does not fit into memory is refused, not put on the disk.
            .with_disk_manager_builder(
                DiskManagerBuilder::default().with_mode(DiskManagerMode::Disabled),
            )
            .build_arc()
            .map_err(refused)?;
        let folder = list_of(&path)
            .build()
            .await
            .map_err(|e| AnalyticsInfraError::analytics(e.to_string()))?;
        carry_over(&path, &folder).await.map_err(refused)?;
        Ok(Self {
            path,
            folder: Arc::new(folder),
            taking_off: Arc::default(),
            runtime,
            limits,
        })
    }

    /// The names on the list, also of a table whose folder somebody has removed.
    ///
    /// # Errors
    ///
    /// When the folder cannot be read.
    pub async fn names(&self) -> Result<Vec<String>, AnalyticsInfraError> {
        names(self.folder.as_ref()).await.map_err(refused)
    }

    /// A table as it is now, or nothing when there is none of this name.
    ///
    /// # Errors
    ///
    /// When it cannot be read.
    pub async fn find(&self, name: &str) -> Result<Option<Found>, AnalyticsInfraError> {
        let Some(table) = self.opened(name).await.map_err(said)? else {
            return Ok(None);
        };
        let schema = Schema::from(table.schema());
        let columns = schema.fields().iter();
        Ok(Some(Found {
            version: table.version().version,
            columns: columns
                .map(|c| (c.name().clone(), c.metadata().clone()))
                .collect(),
            about: schema.metadata,
        }))
    }

    /// The folder of a table, or nothing when the name is not on the list. It is there to be told to
    /// somebody: who reads a table takes [`Self::find`] or a query.
    ///
    /// # Errors
    ///
    /// When the list cannot be read.
    pub async fn place(&self, name: &str) -> Result<Option<PathBuf>, AnalyticsInfraError> {
        let which = DescribeTableRequest {
            id: Some(vec![name.to_owned()]),
            ..Default::default()
        };
        match self.folder.describe_table(which).await {
            Ok(table) => Ok(table.location.and_then(|place| {
                let folder = place.rsplit('/').next()?;
                Some(self.path.join(folder))
            })),
            Err(e) if is_missing(&e) => Ok(None),
            Err(e) => Err(said(e)),
        }
    }

    /// Takes the folder of a table out of its place by one rename, so that its name is free again, and
    /// says where it is then. Nothing is changed when there is no such folder.
    ///
    /// The list still has the name, as when somebody has removed the folder. The disk has the rename
    /// when this answers.
    ///
    /// # Errors
    ///
    /// When the list cannot be read, or the folder cannot be renamed or the disk does not take it.
    pub async fn put_aside(&self, name: &str) -> Result<Option<PathBuf>, AnalyticsInfraError> {
        let Some(place) = self.place(name).await? else {
            return Ok(None);
        };
        // Not at the front, or a folder of an earlier version of ironstar would get on the list anew.
        let aside = format!("{}.aside", uuid::Uuid::new_v4().simple());
        let aside = place.with_added_extension(aside);
        match tokio::fs::rename(&place, &aside).await {
            Ok(()) => {
                flush_folder(&self.path).await?;
                Ok(Some(aside))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(failed_at(&place, &e)),
        }
    }

    /// A table that is on the list and in its folder. Whatever is written with it waits for the disk.
    async fn opened(&self, name: &str) -> lance::Result<Option<Dataset>> {
        let folder = Arc::clone(&self.folder);
        let table = async {
            let table = DatasetBuilder::from_namespace(folder, vec![name.to_owned()]);
            let table = table.await?;
            table.with_storage_options(waiting()).load().await
        };
        match table.await {
            Ok(table) => Ok(Some(table)),
            Err(e) if is_missing(&e) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Whether a table can be called this: small letters, digits, `_` and `-`.
    #[must_use]
    pub fn is_a_name(text: &str) -> bool {
        let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || "_-".contains(c);
        !text.is_empty() && text.chars().all(plain)
    }

    /// Makes a table with what is to be said about it, and answers with its version.
    ///
    /// The files come first and the name second. The name is given in one step, and only to one: of
    /// two who make the same table at once, the other gets an error. If the program ends between
    /// the two steps, the files lie there and are no table, and nothing removes them.
    /// When it answers, the disk has the files, the name, and the folders that lead to them. So
    /// whoever writes into the log afterwards that the table is there is right also after a loss of
    /// power.
    ///
    /// A name whose folder somebody has removed is free again.
    ///
    /// # Errors
    ///
    /// When a table of this name exists, the name is not of small letters, digits, `_` and `-`, or
    /// the columns do not have the same length. When the disk does not take all of it, the table can
    /// be there nevertheless; [`Self::flush`] tries that again.
    pub async fn create(
        &self,
        name: &str,
        about: HashMap<String, String>,
        columns: Vec<NewColumn>,
    ) -> Result<u64, AnalyticsInfraError> {
        if !Self::is_a_name(name) {
            return Err(AnalyticsInfraError::analytics(format!(
                "not a name for a table: {name}"
            )));
        }
        self.take_off_if_gone(name).await?;
        let rows = to_rows(about, columns)?;
        // As the format has it: something that no other table has, and the name for people.
        let folder = format!("{}_{name}", uuid::Uuid::new_v4().simple());
        let place = self.path.join(&folder);
        let new = Unfinished(Some(place.clone()));
        let table = write(rows, &place).await.map_err(said)?;
        // From here on the name can be given at any moment, also when nobody waits for it any more.
        new.stays();
        if let Err(e) = register(self.folder.as_ref(), name, &folder).await {
            // Only where the list is certain to name another folder, this one belongs to nobody.
            match self.place(name).await {
                Ok(Some(given)) if given == place => {}
                Ok(Some(_)) => {
                    let _ = tokio::fs::remove_dir_all(&place).await;
                    return Err(said(e));
                }
                Ok(None) | Err(_) => return Err(said(e)),
            }
        }
        // `local_fsync` flushes these folders as well. But when that fails after the new version has
        // got its name, Lance finds the version there and calls it written (`verify_commit_outcome`,
        // `manifest_commit_landed`). And another program can have made the list a moment ago.
        let list = self.path.join(LIST);
        for changed in [
            &place.join(VERSIONS),
            &list.join(VERSIONS),
            &list,
            &self.path,
        ] {
            flush_folder(changed).await?;
        }
        // It only takes space. The next one tries it again.
        let _ = self.remove_old_lists().await;
        Ok(table.version().version)
    }

    /// Waits until the disk has a table that was found, and its name. [`Self::create`] has waited
    /// already. But the program can have ended while it made the table, or have been a version of
    /// ironstar that did not wait, and then others see files that the disk does not have yet.
    /// So whoever found a table calls this before he writes into the log that it is there.
    ///
    /// # Errors
    ///
    /// When there is no such table, or the disk does not take it.
    pub async fn flush(&self, name: &str) -> Result<(), AnalyticsInfraError> {
        let Some(place) = self.place(name).await? else {
            return Err(AnalyticsInfraError::analytics(format!(
                "there is no table {name}"
            )));
        };
        for all in [place, self.path.join(LIST)] {
            let flushed = tokio::task::spawn_blocking({
                let all = all.clone();
                move || flush_all(&all)
            });
            let flushed = flushed.await.map_err(std::io::Error::other);
            flushed.flatten().map_err(|e| failed_at(&all, &e))?;
        }
        flush_folder(&self.path).await
    }

    /// Takes a name off the list whose folder is gone.
    async fn take_off_if_gone(&self, name: &str) -> Result<(), AnalyticsInfraError> {
        let _alone = self.taking_off.lock().await;
        let Some(place) = self.place(name).await? else {
            return Ok(());
        };
        // Lance says of a folder that cannot be read, or has lost a part, that there is no table.
        // It can be mended, so only a folder that is not there gives its name back.
        let there = tokio::fs::symlink_metadata(&place).await;
        if !there.is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) {
            return Err(AnalyticsInfraError::analytics(format!(
                "there is a table {name} already"
            )));
        }
        let which = DeregisterTableRequest {
            id: Some(vec![name.to_owned()]),
            ..Default::default()
        };
        self.folder.deregister_table(which).await.map_err(said)?;
        Ok(())
    }

    async fn remove_old_lists(&self) -> lance::Result<()> {
        let list = Dataset::open(&self.path.join(LIST).display().to_string()).await?;
        if !list.version().version.is_multiple_of(OLD_LISTS) {
            return Ok(());
        }
        let policy = CleanupPolicyBuilder::default().retain_n_versions(&list, KEPT_LISTS);
        list.cleanup_with_policy(policy.await?.build()).await?;
        Ok(())
    }

    /// Makes a table, or leaves the one that is there: the first of a name stays, also when
    /// two are made at once. Whoever calls this reads afterwards what is kept.
    ///
    /// # Errors
    ///
    /// As [`Self::create`], but not when the table exists.
    pub async fn keep(
        &self,
        name: &str,
        about: HashMap<String, String>,
        columns: Vec<NewColumn>,
    ) -> Result<(), AnalyticsInfraError> {
        match self.create(name, about, columns).await {
            Ok(_) => Ok(()),
            Err(e) => match self.find(name).await? {
                // Whoever has made it can still be waiting for the disk.
                Some(_) => self.flush(name).await,
                None => Err(e),
            },
        }
    }

    /// Whether this version of a table has exactly these columns with these values, in this order
    /// of rows. The limits of queries do not count here.
    ///
    /// # Errors
    ///
    /// When it cannot be read, or the columns do not have the same length.
    pub async fn holds(
        &self,
        name: &str,
        version: u64,
        columns: Vec<NewColumn>,
    ) -> Result<bool, AnalyticsInfraError> {
        let Some(table) = self.opened(name).await.map_err(said)? else {
            return Ok(false);
        };
        let read = async {
            let table = table.checkout_version(version).await?;
            table.scan().try_into_batch().await
        };
        let there = read.await.map_err(said)?;
        let rows = to_rows(HashMap::new(), columns)?;
        Ok(there.schema().fields() == rows.schema().fields() && there.columns() == rows.columns())
    }

    /// These tables, each under the name that a query says. No other table and no other version can
    /// be read, whatever lies in the folder. Whoever calls this answers for where they come from. In
    /// ironstar the log says them, for what people ask (`application::data::readable`) and for what
    /// a run reads (`application::runs`). Only a run's own table is taken as the folder has it: no
    /// event names it before it is whole, and it has to say itself what it was made from.
    #[must_use]
    pub fn only(&self, tables: HashMap<String, Named>) -> Readable {
        Readable {
            tables: self.clone(),
            named: Arc::new(tables),
        }
    }

    /// Whoever asks has an ending after the limit in any case. The work itself pauses between
    /// two batches of rows and ends there; one call of a function on one value does not pause.
    async fn within_time<T: Send + 'static>(
        &self,
        work: impl Future<Output = Result<T, DataFusionError>> + Send + 'static,
    ) -> Result<T, AnalyticsInfraError> {
        let queries = QUERIES
            .as_ref()
            .map_err(|e| AnalyticsInfraError::analytics(e.to_string()))?;
        // Dropping the set aborts its task.
        let mut running = JoinSet::new();
        running.spawn_on(work, queries.handle());
        match tokio::time::timeout(self.limits.time, running.join_next()).await {
            Ok(Some(Ok(done))) => done.map_err(refused),
            Ok(_) => Err(AnalyticsInfraError::analytics(
                "the query ended by a fault in the program",
            )),
            Err(_) => Err(AnalyticsInfraError::analytics(format!(
                "the query took longer than {} s",
                self.limits.time.as_secs_f32()
            ))),
        }
    }
}

/// Notes on the span of a query how it ended.
fn noted<T>(
    done: Result<T, AnalyticsInfraError>,
    rows: impl FnOnce(&T) -> usize,
) -> Result<T, AnalyticsInfraError> {
    let span = tracing::Span::current();
    span.record("succeeded", done.is_ok());
    if let Ok(done) = &done {
        // An unsigned number would arrive as a text at a collector.
        span.record("rows", i64::try_from(rows(done)).unwrap_or(i64::MAX));
    }
    done
}

impl Readable {
    /// A query that its span calls by this word. The query itself is not sent anywhere, because a
    /// person can have written it.
    #[must_use]
    pub const fn called(&self, word: &'static str) -> Asking<'_> {
        Asking { of: self, word }
    }
}

impl Asking<'_> {
    /// How many rows a query answers with.
    ///
    /// Dropping the future stops the work, at the next place where it pauses.
    ///
    /// # Errors
    ///
    /// When it is not a query that only reads, fails, or meets the limit of time or memory.
    #[tracing::instrument(name = "query", skip_all, fields(app.query = self.word, rows, succeeded))]
    pub async fn count(&self, sql: &str) -> Result<usize, AnalyticsInfraError> {
        let (readable, sql) = (self.of.clone(), sql.to_owned());
        let count = self
            .of
            .tables
            .within_time(async move {
                readable
                    .ask(&sql)
                    .await?
                    .try_fold(0, |sum, batch| async move { Ok(sum + batch.num_rows()) })
                    .await
            })
            .await;
        noted(count, |count| *count)
    }

    /// What a query answers.
    ///
    /// # Errors
    ///
    /// As [`Self::count`], and when there are more rows than the limit.
    #[tracing::instrument(name = "query", skip_all, fields(app.query = self.word, rows, succeeded))]
    pub async fn rows(&self, sql: &str) -> Result<Rows, AnalyticsInfraError> {
        let (readable, sql) = (self.of.clone(), sql.to_owned());
        let rows = self
            .of
            .tables
            .within_time(async move {
                let mut stream = readable.ask(&sql).await?;
                let schema = stream.schema();
                let mut answer = Rows {
                    columns: schema.fields().iter().map(|f| f.name().clone()).collect(),
                    rows: Vec::new(),
                };
                while let Some(batch) = stream.try_next().await? {
                    readable.within_rows(answer.rows.len() + batch.num_rows())?;
                    add(&mut answer.rows, &batch)?;
                }
                Ok(answer)
            })
            .await;
        noted(rows, |answer| answer.rows.len())
    }

    /// The same as columns, for a program.
    ///
    /// # Errors
    ///
    /// As [`Self::rows`], and when a column is of a kind that a new table cannot have.
    #[tracing::instrument(name = "query", skip_all, fields(app.query = self.word, rows, succeeded))]
    pub async fn columns(&self, sql: &str) -> Result<Vec<NewColumn>, AnalyticsInfraError> {
        let (readable, sql) = (self.of.clone(), sql.to_owned());
        let rows = self
            .of
            .tables
            .within_time(async move {
                let mut stream = readable.ask(&sql).await?;
                let (mut batches, mut count) = (Vec::new(), 0);
                while let Some(batch) = stream.try_next().await? {
                    count += batch.num_rows();
                    readable.within_rows(count)?;
                    batches.push(batch);
                }
                Ok(concat_batches(&stream.schema(), &batches)?)
            })
            .await;
        from_rows(&noted(rows, RecordBatch::num_rows)?)
    }
}

impl Readable {
    fn within_rows(&self, count: usize) -> Result<(), DataFusionError> {
        let most = self.tables.limits.rows;
        if count > most {
            return Err(DataFusionError::ResourcesExhausted(format!(
                "the answer has more than {most} rows"
            )));
        }
        Ok(())
    }

    async fn ask(&self, sql: &str) -> Result<SendableRecordBatchStream, DataFusionError> {
        let tables = Arc::new(NamedTables {
            named: Arc::clone(&self.named),
            folder: Arc::clone(&self.tables.folder),
        });
        let catalog = MemoryCatalogProvider::new();
        catalog.register_schema(SCHEMA, tables)?;
        let config = SessionConfig::new()
            .with_default_catalog_and_schema("ironstar", SCHEMA)
            .with_create_default_catalog_and_schema(false);
        let session = SessionContext::new_with_config_rt(config, Arc::clone(&self.tables.runtime));
        session.register_catalog("ironstar", Arc::new(catalog));
        // Without these options COPY writes a file anywhere, CREATE EXTERNAL TABLE reads one
        // from anywhere, and SET lifts the limits.
        let only_reading = SQLOptions::new()
            .with_allow_ddl(false)
            .with_allow_dml(false)
            .with_allow_statements(false);
        session
            .sql_with_options(sql, only_reading)
            .await?
            .execute_stream()
            .await
    }
}

pub(crate) fn to_rows(
    about: HashMap<String, String>,
    columns: Vec<NewColumn>,
) -> Result<RecordBatch, AnalyticsInfraError> {
    let (fields, columns): (Vec<Field>, Vec<ArrayRef>) = columns
        .into_iter()
        .map(|column| {
            let values: ArrayRef = match column.values {
                Values::Whole(v) => Arc::new(UInt32Array::from(v)),
                Values::Decimal(v) => Arc::new(Float64Array::from(v)),
                Values::Text(v) => Arc::new(StringArray::from(v)),
            };
            let whole = *values.data_type() == DataType::UInt32;
            let field = Field::new(column.name, values.data_type().clone(), !whole);
            (field.with_metadata(column.about), values)
        })
        .unzip();
    let schema = Arc::new(Schema::new_with_metadata(fields, about));
    RecordBatch::try_new(schema, columns).map_err(|e| AnalyticsInfraError::analytics(e.to_string()))
}

/// The reverse. Only the kinds of columns that a new table can have.
pub(crate) fn from_rows(rows: &RecordBatch) -> Result<Vec<NewColumn>, AnalyticsInfraError> {
    let schema = rows.schema();
    let columns = schema.fields().iter().zip(rows.columns());
    columns
        .map(|(field, values)| {
            let values = match values.data_type() {
                DataType::UInt32 if values.null_count() == 0 => {
                    Values::Whole(values.as_primitive::<UInt32Type>().values().to_vec())
                }
                DataType::Float64 => {
                    Values::Decimal(values.as_primitive::<Float64Type>().iter().collect())
                }
                DataType::Utf8 => {
                    let text = values.as_string::<i32>().iter();
                    Values::Text(text.map(|t| t.map(str::to_owned)).collect())
                }
                other => {
                    return Err(AnalyticsInfraError::analytics(format!(
                        "column {} has the unsupported type {other}",
                        field.name()
                    )));
                }
            };
            Ok(NewColumn {
                name: field.name().clone(),
                about: field.metadata().clone(),
                values,
            })
        })
        .collect()
}

fn refused(e: DataFusionError) -> AnalyticsInfraError {
    AnalyticsInfraError::analytics(e.strip_backtrace())
}

fn outside(e: impl std::error::Error + Send + Sync + 'static) -> DataFusionError {
    DataFusionError::External(Box::new(e))
}

#[expect(clippy::needless_pass_by_value, reason = "for `map_err`")]
fn said(e: lance::Error) -> AnalyticsInfraError {
    AnalyticsInfraError::analytics(e.to_string())
}

/// Whether it says that a table is not there, on the list or in its folder.
fn is_missing(e: &lance::Error) -> bool {
    match e {
        // One stands within another.
        lance::Error::Namespace { source, .. } => match source.downcast_ref::<lance::Error>() {
            Some(within) => is_missing(within),
            None => matches!(
                source.downcast_ref::<NamespaceError>(),
                Some(NamespaceError::TableNotFound { .. })
            ),
        },
        lance::Error::DatasetNotFound { .. } => true,
        _ => false,
    }
}

/// What Lance is told wherever it writes: to wait until the disk has each file and its name. By itself
/// it does not wait, and after a loss of power the log could name a table without its rows.
///
/// `clippy.toml` refuses the functions of Lance that would write without it.
fn waiting() -> HashMap<String, String> {
    HashMap::from([("local_fsync".to_owned(), "true".to_owned())])
}

/// Writes the files of a new table.
#[expect(clippy::disallowed_methods, reason = "it waits for the disk")]
async fn write(rows: RecordBatch, place: &Path) -> lance::Result<Dataset> {
    let options = StorageOptionsAccessor::with_static_options(waiting());
    let how = WriteParams {
        mode: WriteMode::Create,
        store_params: Some(ObjectStoreParams {
            storage_options_accessor: Some(Arc::new(options)),
            ..Default::default()
        }),
        ..Default::default()
    };
    let schema = rows.schema();
    let rows = RecordBatchIterator::new([Ok(rows)], schema);
    Dataset::write(rows, &place.display().to_string(), Some(how)).await
}

/// The list of the tables in a folder. Its options do not reach the tables themselves.
#[expect(clippy::disallowed_methods, reason = "it waits for the disk")]
fn list_of(folder: &Path) -> DirectoryNamespaceBuilder {
    DirectoryNamespaceBuilder::new(folder.display().to_string())
        .storage_options(waiting())
        .manifest_enabled(true)
        // Else a name would be looked for among the folders and not on the list.
        .dir_listing_enabled(false)
}

fn failed_at(place: &Path, e: &std::io::Error) -> AnalyticsInfraError {
    AnalyticsInfraError::analytics(format!("{}: {e}", place.display()))
}

/// Waits until the disk has the names in a folder. What is in the files is not meant.
async fn flush_folder(folder: &Path) -> Result<(), AnalyticsInfraError> {
    let flushed = async { tokio::fs::File::open(folder).await?.sync_all().await };
    flushed.await.map_err(|e| failed_at(folder, &e))
}

/// Waits until the disk has a file, or a folder with everything in it.
fn flush_all(place: &Path) -> std::io::Result<()> {
    let file = std::fs::File::open(place)?;
    if file.metadata()?.is_dir() {
        for entry in std::fs::read_dir(place)? {
            match flush_all(&entry?.path()) {
                // An old version of the list can be removed meanwhile.
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                done => done?,
            }
        }
    }
    file.sync_all()
}

/// Gives a name to a folder. Of all who want one name, one gets it.
async fn register(folder: &dyn LanceNamespace, name: &str, place: &str) -> lance::Result<()> {
    let table = RegisterTableRequest {
        id: Some(vec![name.to_owned()]),
        ..RegisterTableRequest::new(place.to_owned())
    };
    folder.register_table(table).await.map(|_| ())
}

/// Puts on the list what an earlier version of ironstar has made, which kept none: each folder
/// `name.lance` was the table `name`. A name that is on the list already keeps its folder.
///
/// `DirectoryNamespace::migrate` does the same, and fails at every start where such a folder has
/// a name that another one has got meanwhile.
async fn carry_over(path: &Path, folder: &dyn LanceNamespace) -> Result<(), DataFusionError> {
    let mut entries = tokio::fs::read_dir(path).await?;
    let mut earlier = Vec::new();
    let mut later = HashSet::new();
    while let Some(entry) = entries.next_entry().await? {
        let place = entry.file_name();
        let Some(place) = place.to_str() else {
            continue;
        };
        if let Some(name) = place.strip_suffix(".lance") {
            if Tables::is_a_name(name) {
                earlier.push(name.to_owned());
            }
        } else if let Some((_, name)) = place.split_once('_') {
            later.insert(name.to_owned());
        }
    }
    if earlier.is_empty() {
        return Ok(());
    }
    let listed = names(folder).await?;
    for name in earlier {
        if listed.contains(&name) {
            if later.contains(&name) {
                tracing::warn!(
                    name,
                    "Two folders have a table of this name. {name}.lance was made by an older ironstar \
                     after a newer one had run; the other folder is the one in use"
                );
            }
            continue;
        }
        if let Err(e) = register(folder, &name, &format!("{name}.lance")).await {
            // Another program can have opened the folder at the same time.
            if !names(folder).await?.contains(&name) {
                return Err(outside(e));
            }
        }
    }
    Ok(())
}

async fn names(folder: &dyn LanceNamespace) -> Result<Vec<String>, DataFusionError> {
    let all = ListTablesRequest {
        id: Some(Vec::new()),
        ..Default::default()
    };
    Ok(folder.list_tables(all).await.map_err(outside)?.tables)
}

/// The tables that a query may read. Each is opened when it is asked for, in its version, and only
/// if it is the one that is meant.
///
/// `lance-namespace-datafusion` offers the same and keeps the opened tables. Its version
/// 15.0.0 waits for ever when a kept table has got a new version, because it changes its list
/// while it holds it. That is mended on the main branch of Lance, in
/// <https://github.com/lance-format/lance/blob/main/rust/lance-namespace-datafusion/src/schema.rs>;
/// with a release that has it, this can go.
#[derive(Debug)]
struct NamedTables {
    folder: Arc<dyn LanceNamespace>,
    named: Arc<HashMap<String, Named>>,
}

#[async_trait::async_trait]
impl SchemaProvider for NamedTables {
    fn table_names(&self) -> Vec<String> {
        self.named.keys().cloned().collect()
    }

    fn table_exist(&self, name: &str) -> bool {
        self.named.contains_key(name)
    }

    async fn table(&self, name: &str) -> Result<Option<Arc<dyn TableProvider>>, DataFusionError> {
        let Some(named) = self.named.get(name) else {
            return Ok(None);
        };
        let place = vec![named.table.clone()];
        let table = DatasetBuilder::from_namespace(Arc::clone(&self.folder), place)
            .await
            .map_err(outside)?
            .with_version(named.version)
            .load()
            .await
            .map_err(outside)?;
        if !(named.is_meant)(&Schema::from(table.schema()).metadata) {
            return Err(DataFusionError::Plan(format!(
                "the table {} is not the one that was accepted",
                named.table
            )));
        }
        Ok(Some(Arc::new(LanceTableProvider::new(
            Arc::new(table),
            false,
            false,
        ))))
    }
}

/// Numbers and truth values as such, everything else as text.
fn add(rows: &mut Vec<Vec<serde_json::Value>>, batch: &RecordBatch) -> Result<(), DataFusionError> {
    let first = rows.len();
    rows.resize_with(first + batch.num_rows(), Vec::new);
    for column in batch.columns() {
        for (row, value) in rows.iter_mut().skip(first).zip(values(column)?) {
            row.push(value);
        }
    }
    Ok(())
}

fn values(column: &ArrayRef) -> Result<Vec<serde_json::Value>, DataFusionError> {
    let kind = column.data_type();
    Ok(if *kind == DataType::Boolean {
        column.as_boolean().iter().map(Into::into).collect()
    } else if kind.is_integer() && *kind != DataType::UInt64 {
        let numbers = cast(column, &DataType::Int64)?;
        numbers
            .as_primitive::<Int64Type>()
            .iter()
            .map(Into::into)
            .collect()
    } else if kind.is_floating() {
        let numbers = cast(column, &DataType::Float64)?;
        numbers
            .as_primitive::<Float64Type>()
            .iter()
            .map(Into::into)
            .collect()
    } else {
        let text = ArrayFormatter::try_new(column, &FormatOptions::default())?;
        (0..column.len())
            .map(|i| match column.is_null(i) {
                true => serde_json::Value::Null,
                false => text.value(i).to_string().into(),
            })
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// For these tests everything may be read as it is now.
    impl Tables {
        async fn as_it_is(&self) -> Readable {
            let mut all = HashMap::new();
            for name in self.names().await.unwrap() {
                if let Some(there) = self.find(&name).await.unwrap() {
                    all.insert(name.clone(), Named::known(name, there.version));
                }
            }
            self.only(all)
        }

        async fn count(&self, sql: &str) -> Result<usize, AnalyticsInfraError> {
            self.as_it_is().await.called("test").count(sql).await
        }

        async fn rows(&self, sql: &str) -> Result<Rows, AnalyticsInfraError> {
            self.as_it_is().await.called("test").rows(sql).await
        }
    }

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("ironstar-tables-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(path.join("sets")).unwrap();
            Self(path.canonicalize().unwrap())
        }

        async fn write(&self, name: &str, years: &[u32]) {
            let amounts = years
                .iter()
                .map(|y| (y % 2 == 0).then_some(f64::from(*y) / 2.0));
            let column = |name: &str, values| NewColumn {
                name: name.to_owned(),
                about: HashMap::new(),
                values,
            };
            self.open(Limits::default())
                .await
                .create(
                    name,
                    HashMap::new(),
                    vec![
                        column("year", Values::Whole(years.to_vec())),
                        column("amount", Values::Decimal(amounts.collect())),
                        column(
                            "note",
                            Values::Text(vec![Some("invented".to_owned()); years.len()]),
                        ),
                    ],
                )
                .await
                .unwrap();
        }

        async fn open(&self, limits: Limits) -> Tables {
            Tables::open(&self.0.join("sets"), limits).await.unwrap()
        }

        fn files(&self) -> Vec<PathBuf> {
            fn walk(at: &Path, all: &mut Vec<PathBuf>) {
                for entry in std::fs::read_dir(at).unwrap() {
                    let path = entry.unwrap().path();
                    if path.is_dir() {
                        walk(&path, all)
                    } else {
                        all.push(path)
                    }
                }
            }
            let mut all = Vec::new();
            walk(&self.0, &mut all);
            all.sort();
            all
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[tokio::test]
    async fn a_table_is_asked_by_its_name() {
        let folder = Folder::new("name");
        folder.write("days", &[1900, 1901]).await;
        let tables = folder.open(Limits::default()).await;

        assert_eq!(tables.names().await.unwrap(), ["days"]);
        assert_eq!(tables.count("select * from days").await.unwrap(), 2);
        let answer = tables
            .rows("select * from data.days order by year")
            .await
            .unwrap();
        assert_eq!(answer.columns, ["year", "amount", "note"]);
        assert_eq!(
            answer.rows,
            [
                vec![json!(1900), json!(950.0), json!("invented")],
                vec![json!(1901), json!(null), json!("invented")]
            ]
        );
        assert!(tables.count("select * from weeks").await.is_err());
    }

    /// The connector of Lance 15.0.0 waits for ever at the last of these.
    #[tokio::test]
    async fn what_comes_later_is_found() {
        let folder = Folder::new("later");
        let tables = folder.open(Limits::default()).await;
        assert_eq!(tables.names().await.unwrap(), Vec::<String>::new());

        folder.write("days", &[1900]).await;
        assert_eq!(tables.count("select * from days").await.unwrap(), 1);
        let mut days = tables.opened("days").await.unwrap().unwrap();
        days.delete("year = 1900").await.unwrap();
        assert_eq!(tables.count("select * from days").await.unwrap(), 0);
    }

    fn days_in(version: u64) -> HashMap<String, Named> {
        HashMap::from([("days".into(), Named::known("days".into(), version))])
    }

    #[tokio::test]
    async fn only_what_is_named_can_be_read_and_in_that_version() {
        let folder = Folder::new("only");
        folder.write("days", &[1900]).await;
        folder.write("weeks", &[1900]).await;
        let tables = folder.open(Limits::default()).await;
        let first = tables.only(days_in(1));
        let mut days = tables.opened("days").await.unwrap().unwrap();
        days.delete("year = 1900").await.unwrap();

        assert_eq!(
            first
                .called("test")
                .count("select * from days")
                .await
                .unwrap(),
            1
        );
        let second = tables.only(days_in(2));
        assert_eq!(
            second
                .called("test")
                .count("select * from days")
                .await
                .unwrap(),
            0
        );
        assert!(
            first
                .called("test")
                .count("select * from weeks")
                .await
                .is_err()
        );
        let third = tables.only(days_in(3));
        assert!(
            third
                .called("test")
                .count("select * from days")
                .await
                .is_err()
        );
        // Another name in the query than in the folder, and a table that is not the one meant.
        let mut other = days_in(1);
        let named = other.remove("days").unwrap();
        other.insert("of_1900".into(), named.clone());
        let renamed = tables.only(other);
        assert_eq!(
            renamed
                .called("test")
                .count("select * from of_1900")
                .await
                .unwrap(),
            1
        );
        assert!(
            renamed
                .called("test")
                .count("select * from days")
                .await
                .is_err()
        );
        let is_meant =
            Arc::new(|about: &HashMap<String, String>| about.contains_key("description"));
        let other = Named { is_meant, ..named };
        let other = tables.only([("days".into(), other)].into());
        let why = other
            .called("test")
            .count("select * from days")
            .await
            .unwrap_err();
        assert!(why.to_string().contains("not the one"), "{why}");
        let none = tables.only(HashMap::new());
        assert!(
            none.called("test")
                .count("select * from days")
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn a_query_reads_the_folder_and_changes_nothing() {
        let folder = Folder::new("reads");
        folder.write("days", &[1900]).await;
        let outside = folder.0.join("outside.csv");
        std::fs::write(&outside, "a\n1\n").unwrap();
        let tables = folder.open(Limits::default()).await;
        let before = folder.files();

        let (outside, written) = (outside.display(), folder.0.join("written.csv"));
        for sql in [
            format!(
                "copy (select 1 as a) to '{}' stored as csv",
                written.display()
            ),
            format!("create external table t stored as csv location '{outside}'"),
            "set datafusion.execution.batch_size = 1".to_owned(),
            format!("select * from '{outside}'"),
            "insert into days values (1901, 1.0, 'x')".to_owned(),
            "delete from days".to_owned(),
            "update days set amount = 0".to_owned(),
            "drop table days".to_owned(),
            "create table mine as select 1 as a".to_owned(),
            "select 1; select 2".to_owned(),
        ] {
            assert!(tables.count(&sql).await.is_err(), "{sql}");
        }
        assert_eq!(folder.files(), before);
        assert_eq!(tables.count("select * from days").await.unwrap(), 1);
    }

    #[tokio::test]
    async fn a_query_ends_at_a_limit() {
        let folder = Folder::new("limits");
        let endless = "select count(*) from generate_series(1, 100000000000) a(x) where x % 7 = 3";
        let short = folder
            .open(Limits {
                time: Duration::from_millis(200),
                ..Limits::default()
            })
            .await;
        let said = short.count(endless).await.unwrap_err().to_string();
        assert!(said.contains("longer than"), "{said}");

        let small = folder
            .open(Limits {
                memory: 1 << 20,
                rows: 3,
                ..Limits::default()
            })
            .await;
        let sorted = "select x from generate_series(1, 5000000) a(x) order by x % 1000, x";
        let said = small.count(sorted).await.unwrap_err().to_string();
        assert!(said.contains("Resources exhausted"), "{said}");
        assert_eq!(
            small
                .rows("select x from generate_series(1, 3) a(x)")
                .await
                .unwrap()
                .rows
                .len(),
            3
        );
        let said = small
            .rows("select x from generate_series(1, 4) a(x)")
            .await
            .unwrap_err()
            .to_string();
        assert!(said.contains("more than 3 rows"), "{said}");
    }

    #[tokio::test]
    async fn the_longest_queries_leave_the_program_alive() {
        let folder = Folder::new("deep");
        folder.write("days", &[1900]).await;
        let tables = folder.open(Limits::default()).await;
        for (start, more, times, end) in [
            // The time grows with the square of the length, so not the longest here.
            ("select 1", "+1", 1_000, ""),
            (
                "select count(*) from days where year=1",
                " or year=2",
                990,
                "",
            ),
            ("select 1", " union all select 1", 520, ""),
            ("select 1 in (1", ",1", 4_990, ")"),
            ("select ", "- ", 4_990, "1"),
            ("select ", "abs(", 2_490, "1"),
        ] {
            let sql = format!("{start}{}{end}", more.repeat(times));
            // Some are refused. What counts is that there is an answer.
            let _ = tables.count(&sql).await;
        }
        assert_eq!(tables.count("select 1").await.unwrap(), 1);
    }

    #[tokio::test]
    async fn a_fault_in_a_query_ends_only_that_query() {
        let folder = Folder::new("fault");
        folder.write("days", &[1900]).await;
        let tables = folder.open(Limits::default()).await;
        let real = tables.path.is_absolute();
        #[expect(clippy::panic, reason = "the fault")]
        let fault = async move {
            if real {
                panic!("a fault");
            }
            Ok(())
        };
        assert!(tables.within_time(fault).await.is_err());
        assert_eq!(tables.count("select 1").await.unwrap(), 1);
    }

    #[tokio::test]
    async fn a_call_that_never_pauses_is_answered_in_time() {
        let folder = Folder::new("pause");
        folder.write("days", &[1900]).await;
        let tables = folder
            .open(Limits {
                time: Duration::from_millis(200),
                ..Limits::default()
            })
            .await;
        // The work holds its thread until the answer is here, so no clock has to be read.
        let (answered, wait) = std::sync::mpsc::channel::<()>();
        let work = async move {
            let _ = wait.recv_timeout(Duration::from_secs(30));
            Ok(())
        };
        assert!(tables.within_time(work).await.is_err());
        drop(answered);
    }

    #[tokio::test]
    async fn a_table_is_made_once() {
        let folder = Folder::new("once");
        folder.write("days", &[1900]).await;
        let tables = folder.open(Limits::default()).await;
        let years = |n: usize| {
            vec![
                NewColumn {
                    name: "year".into(),
                    about: HashMap::new(),
                    values: Values::Whole(vec![1; 2]),
                },
                NewColumn {
                    name: "text".into(),
                    about: HashMap::new(),
                    values: Values::Text(vec![None; n]),
                },
            ]
        };
        assert!(
            tables
                .create("days", HashMap::new(), years(2))
                .await
                .is_err()
        );
        assert!(
            tables
                .create("../weeks", HashMap::new(), years(2))
                .await
                .is_err()
        );
        assert!(
            tables
                .create("weeks", HashMap::new(), years(3))
                .await
                .is_err()
        );
        assert_eq!(tables.names().await.unwrap(), ["days"]);
        assert_eq!(tables.count("select * from days").await.unwrap(), 1);
    }

    #[tokio::test]
    async fn of_two_that_keep_a_table_at_once_the_first_stays() {
        let folder = Folder::new("keep");
        for round in 0..20 {
            let name = format!("t{round}");
            let mut both = JoinSet::new();
            for value in 0..8_u32 {
                let (tables, name) = (folder.open(Limits::default()).await, name.clone());
                both.spawn(async move {
                    let column = NewColumn {
                        name: "a".into(),
                        about: HashMap::new(),
                        values: Values::Whole(vec![value; 3]),
                    };
                    tables.keep(&name, HashMap::new(), vec![column]).await
                });
            }
            while let Some(kept) = both.join_next().await {
                kept.unwrap().unwrap();
            }
            let tables = folder.open(Limits::default()).await;
            assert_eq!(tables.find(&name).await.unwrap().unwrap().version, 1);
            let all = tables.as_it_is().await;
            let columns = all
                .called("test")
                .columns(&format!("select a from {name}"))
                .await
                .unwrap();
            let Values::Whole(values) = &columns[0].values else {
                unreachable!("whole numbers were kept")
            };
            assert!(values.len() == 3 && values.iter().all(|v| *v == values[0]));
        }
    }

    impl Folder {
        /// Tables as the earlier versions of ironstar have left them: each in a folder of its
        /// name, and no list.
        async fn earlier(&self, names: &[&str]) {
            for name in names {
                self.write(name, &[1900, 1901]).await;
                let place = self.open(Limits::default()).await.place(name).await;
                let earlier = self.0.join("sets").join(format!("{name}.lance"));
                std::fs::rename(place.unwrap().unwrap(), earlier).unwrap();
            }
            std::fs::remove_dir_all(self.0.join("sets").join(LIST)).unwrap();
        }
    }

    #[tokio::test]
    async fn tables_of_an_earlier_version_are_carried_over() {
        let folder = Folder::new("earlier");
        folder.earlier(&["days-1", "days-2", "weeks"]).await;
        // As if the program had ended after the first of them.
        let list = list_of(&folder.0.join("sets")).build().await.unwrap();
        register(&list, "days-1", "days-1.lance").await.unwrap();

        let mut all = JoinSet::new();
        for _ in 0..8 {
            let place = folder.0.join("sets");
            all.spawn(async move { Tables::open(&place, Limits::default()).await });
        }
        while let Some(opened) = all.join_next().await {
            let mut names = opened.unwrap().unwrap().names().await.unwrap();
            names.sort();
            assert_eq!(names, ["days-1", "days-2", "weeks"]);
        }
        let tables = folder.open(Limits::default()).await;
        for name in ["days-1", "days-2", "weeks"] {
            let all = format!(r#"select * from "{name}""#);
            assert_eq!(tables.count(&all).await.unwrap(), 2);
            let place = folder.0.join("sets").join(format!("{name}.lance"));
            assert_eq!(tables.place(name).await.unwrap(), Some(place));
        }
        let before = folder.files();
        folder.open(Limits::default()).await;
        assert_eq!(folder.files(), before);
    }

    /// An earlier version of ironstar does not see the list, and can make a table of a name that is on
    /// it.
    #[tokio::test]
    async fn a_name_on_the_list_keeps_its_folder() {
        let folder = Folder::new("clash");
        folder.earlier(&["days"]).await;
        let other = folder.0.join("days.lance");
        std::fs::rename(folder.0.join("sets/days.lance"), &other).unwrap();
        folder.write("days", &[1900]).await;
        std::fs::rename(&other, folder.0.join("sets/days.lance")).unwrap();
        let tables = folder.open(Limits::default()).await;
        assert_eq!(tables.count("select * from days").await.unwrap(), 1);
    }

    #[tokio::test]
    async fn an_empty_folder_stays_empty_when_it_is_opened() {
        let folder = Folder::new("empty");
        let tables = folder.open(Limits::default()).await;
        assert!(tables.names().await.unwrap().is_empty());
        assert!(tables.find("days").await.unwrap().is_none());
        assert!(tables.place("days").await.unwrap().is_none());
        assert!(folder.files().is_empty());
    }

    /// The program ends after the files and before the name.
    #[tokio::test]
    async fn files_without_a_name_are_no_table() {
        let folder = Folder::new("nameless");
        folder.write("days", &[1900, 1901]).await;
        std::fs::remove_dir_all(folder.0.join("sets").join(LIST)).unwrap();
        let left = folder.files();

        let tables = folder.open(Limits::default()).await;
        assert!(tables.names().await.unwrap().is_empty());
        folder.write("days", &[1900]).await;
        assert_eq!(tables.count("select * from days").await.unwrap(), 1);
        // It could be somebody's who is still writing.
        assert!(left.iter().all(|file| file.exists()));
    }

    #[tokio::test]
    async fn of_many_that_make_a_table_at_once_one_is_told_that_it_is_his() {
        let folder = Folder::new("one");
        for round in 0..5 {
            let name = format!("t{round}");
            let mut all = JoinSet::new();
            for value in 0..8_u32 {
                let (tables, name) = (folder.open(Limits::default()).await, name.clone());
                all.spawn(async move {
                    let column = NewColumn {
                        name: "a".into(),
                        about: HashMap::new(),
                        values: Values::Whole(vec![value]),
                    };
                    let made = tables.create(&name, HashMap::new(), vec![column]).await;
                    made.is_ok().then_some(value)
                });
            }
            let made: Vec<_> = all.join_all().await.into_iter().flatten().collect();
            let tables = folder.open(Limits::default()).await;
            let rows = tables.rows(&format!("select a from {name}")).await.unwrap();
            assert_eq!(rows.rows, [[json!(made[0])]]);
            assert_eq!(made.len(), 1);
            // The list, and a folder for each name: what the others wrote is gone.
            let there = std::fs::read_dir(folder.0.join("sets")).unwrap().count();
            assert_eq!(there, round + 2);
        }
    }

    /// Whoever looks at any moment finds a whole table behind every name.
    #[tokio::test]
    async fn the_name_comes_after_the_files() {
        let folder = Arc::new(Folder::new("order"));
        for round in 0..10 {
            let name = format!("t{round}");
            let tables = folder.open(Limits::default()).await;
            let (made_in, called) = (Arc::clone(&folder), name.clone());
            let made = tokio::spawn(async move { made_in.write(&called, &[1900, 1901]).await });
            let named = async {
                while !tables.names().await.unwrap().contains(&name) {
                    tokio::task::yield_now().await;
                }
            };
            let named = tokio::time::timeout(Duration::from_secs(30), named);
            named.await.unwrap();
            assert!(tables.find(&name).await.unwrap().is_some(), "{name}");
            made.await.unwrap();
        }
    }

    #[tokio::test]
    async fn a_name_whose_folder_is_gone_is_free_again() {
        let folder = Folder::new("gone");
        folder.write("days", &[1900]).await;
        let tables = folder.open(Limits::default()).await;
        let place = tables.place("days").await.unwrap().unwrap();
        std::fs::remove_dir_all(&place).unwrap();
        assert!(tables.find("days").await.unwrap().is_none());
        assert!(!tables.holds("days", 1, Vec::new()).await.unwrap());
        folder.write("days", &[1900, 1901]).await;
        assert_eq!(tables.count("select * from days").await.unwrap(), 2);
        assert_ne!(tables.place("days").await.unwrap(), Some(place));
    }

    #[tokio::test]
    async fn a_table_that_cannot_be_read_keeps_its_name() {
        use std::os::unix::fs::PermissionsExt;
        let folder = Folder::new("unreadable");
        folder.write("days", &[1900, 1901]).await;
        let tables = folder.open(Limits::default()).await;
        let place = tables.place("days").await.unwrap().unwrap();
        let may = |mode| {
            std::fs::set_permissions(&place, std::fs::Permissions::from_mode(mode)).unwrap();
        };
        let (versions, away) = (place.join("_versions"), folder.0.join("away"));

        may(0o000);
        assert!(
            tables
                .create("days", HashMap::new(), vec![column()])
                .await
                .is_err()
        );
        may(0o755);
        std::fs::rename(&versions, &away).unwrap();
        std::fs::create_dir(&versions).unwrap();
        assert!(
            tables
                .create("days", HashMap::new(), vec![column()])
                .await
                .is_err()
        );
        std::fs::remove_dir(&versions).unwrap();
        std::fs::rename(&away, &versions).unwrap();

        assert_eq!(tables.count("select * from days").await.unwrap(), 2);
        assert_eq!(tables.place("days").await.unwrap(), Some(place));
    }

    /// Files can be made in a folder that may be written and not read, but nobody can wait until the
    /// disk has their names, because the folder has to be opened for that. So it stands for a disk
    /// that does not take them, and shows on every system whether that is asked at all.
    #[tokio::test]
    async fn a_table_that_the_disk_does_not_take_is_not_made() {
        use std::os::unix::fs::PermissionsExt;
        let folder = Folder::new("unflushed");
        folder.write("days", &[1900]).await;
        let tables = folder.open(Limits::default()).await;
        let sets = folder.0.join("sets");
        let refused = async |unread: &Path, name: &str| {
            let may = |mode| {
                std::fs::set_permissions(unread, std::fs::Permissions::from_mode(mode)).unwrap();
            };
            may(0o300);
            let made = tables.create(name, HashMap::new(), vec![column()]).await;
            may(0o755);
            made.unwrap_err()
        };
        // The files of the table: it has no name yet.
        refused(&sets, "weeks").await;
        assert_eq!(tables.names().await.unwrap(), ["days"]);
        // The rows of the list.
        refused(&sets.join(LIST).join("data"), "weeks").await;
        assert_eq!(tables.names().await.unwrap(), ["days"]);
        // Only the name of the list's new version. Lance itself says nothing of it.
        refused(&sets.join(LIST).join(VERSIONS), "weeks").await;

        folder.write("months", &[1900]).await;
        assert_eq!(tables.count("select * from months").await.unwrap(), 1);
    }

    fn column() -> NewColumn {
        NewColumn {
            name: "a".into(),
            about: HashMap::new(),
            values: Values::Whole(vec![1]),
        }
    }

    #[tokio::test]
    async fn old_lists_do_not_pile_up() {
        let folder = Folder::new("lists");
        let lists = || {
            let lists = folder.0.join("sets").join(LIST).join("_versions");
            std::fs::read_dir(lists).unwrap().count()
        };
        folder.write("days", &[1900]).await;
        let tables = folder.open(Limits::default()).await;
        let version = async || {
            let list = folder.0.join("sets").join(LIST);
            let list = Dataset::open(&list.display().to_string()).await.unwrap();
            list.version().version
        };
        let mut names = 1;
        while version().await < OLD_LISTS - 1 {
            let given = register(tables.folder.as_ref(), &format!("t{names}"), "nowhere").await;
            given.unwrap();
            names += 1;
        }
        assert!(lists() > KEPT_LISTS * 4);
        folder.write("weeks", &[1900]).await;
        assert!(lists() <= KEPT_LISTS + 1, "{}", lists());
        assert_eq!(tables.names().await.unwrap().len(), names + 1);
        assert_eq!(tables.count("select * from days").await.unwrap(), 1);
        folder.write("months", &[1900]).await;
        assert_eq!(tables.count("select * from months").await.unwrap(), 1);
    }

    #[tokio::test]
    async fn without_a_folder_there_are_no_tables() {
        assert!(
            Tables::open(Path::new("/no/such/folder"), Limits::default())
                .await
                .is_err()
        );
    }
}
