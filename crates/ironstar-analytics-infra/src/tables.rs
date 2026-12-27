//! The tables of one folder, and queries that only read them.
//!
//! The folder is a Lance directory namespace: each table is a folder `name.lance` in it, and
//! a query names it `name`. Whoever may ask a query can send any SQL, so a query sees only
//! these tables, and cannot write anywhere. `Limits` says how far its time and memory are
//! limited.

use std::collections::HashMap;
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
use lance::dataset::{WriteMode, WriteParams};
use lance_namespace::LanceNamespace;
use lance_namespace::models::ListTablesRequest;
use lance_namespace_impls::DirectoryNamespaceBuilder;
use tokio::runtime::{Builder, Runtime};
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

/// The folder of a table that is being written. It goes away unless it has got its name.
struct Unfinished(PathBuf);

impl Drop for Unfinished {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Tables {
    /// Opens a folder that exists, and does not write into it.
    ///
    /// # Errors
    ///
    /// When there is no such folder.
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
        // By default the namespace keeps a list of its own, and writes it into the folder.
        let folder = DirectoryNamespaceBuilder::new(path.display().to_string())
            .manifest_enabled(false)
            .build()
            .await
            .map_err(|e| AnalyticsInfraError::analytics(e.to_string()))?;
        Ok(Self {
            path,
            folder: Arc::new(folder),
            runtime,
            limits,
        })
    }

    /// The names of the tables that are in the folder now.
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
        if !self.names().await?.iter().any(|there| there == name) {
            return Ok(None);
        }
        let table = Dataset::open(&self.place(name))
            .await
            .map_err(|e| AnalyticsInfraError::analytics(e.to_string()))?;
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

    fn place(&self, name: &str) -> String {
        let table = self.path.join(format!("{name}.lance"));
        table.display().to_string()
    }

    /// Whether a table can be called this: small letters, digits, `_` and `-`.
    #[must_use]
    pub fn is_a_name(text: &str) -> bool {
        let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || "_-".contains(c);
        !text.is_empty() && text.chars().all(plain)
    }

    /// Makes a table with what is to be said about it, and answers with its version. Whole numbers are never missing.
    ///
    /// # Errors
    ///
    /// When a table of this name exists, the name is not of small letters, digits, `_` and `-`, or
    /// the columns do not have the same length.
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
        if self.names().await?.iter().any(|there| there == name) {
            return Err(AnalyticsInfraError::analytics(format!(
                "there is a table {name} already"
            )));
        }
        let rows = to_rows(about, columns)?;
        let schema = rows.schema();
        let how = WriteParams {
            mode: WriteMode::Create,
            ..Default::default()
        };
        let rows = RecordBatchIterator::new([Ok(rows)], schema);
        // Lance lets two make the same table at once, and the second becomes its version 2. A
        // folder can be renamed to a name with a full folder behind it by nobody.
        let new = Unfinished(
            self.path
                .join(format!(".unfinished-{}", uuid::Uuid::new_v4())),
        );
        let table = Dataset::write(rows, &new.0.display().to_string(), Some(how))
            .await
            .map_err(|e| AnalyticsInfraError::analytics(e.to_string()))?;
        tokio::fs::rename(&new.0, self.place(name))
            .await
            .map_err(|e| AnalyticsInfraError::analytics(format!("table {name}: {e}")))?;
        Ok(table.version().version)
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
                Some(_) => Ok(()),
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
        let read = async {
            let table = Dataset::open(&self.place(name)).await?;
            let table = table.checkout_version(version).await?;
            table.scan().try_into_batch().await
        };
        let there = read
            .await
            .map_err(|e| AnalyticsInfraError::analytics(e.to_string()))?;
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

impl Readable {
    /// How many rows a query answers with.
    ///
    /// Dropping the future stops the work, at the next place where it pauses.
    ///
    /// # Errors
    ///
    /// When it is not a query that only reads, fails, or meets the limit of time or memory.
    pub async fn count(&self, sql: &str) -> Result<usize, AnalyticsInfraError> {
        let (readable, sql) = (self.clone(), sql.to_owned());
        self.tables
            .within_time(async move {
                readable
                    .ask(&sql)
                    .await?
                    .try_fold(0, |sum, batch| async move { Ok(sum + batch.num_rows()) })
                    .await
            })
            .await
    }

    /// What a query answers.
    ///
    /// # Errors
    ///
    /// As [`Self::count`], and when there are more rows than the limit.
    pub async fn rows(&self, sql: &str) -> Result<Rows, AnalyticsInfraError> {
        let (readable, sql) = (self.clone(), sql.to_owned());
        self.tables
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
            .await
    }

    /// The same as columns, for a program.
    ///
    /// # Errors
    ///
    /// As [`Self::rows`], and when a column is of a kind that a new table cannot have.
    pub async fn columns(&self, sql: &str) -> Result<Vec<NewColumn>, AnalyticsInfraError> {
        let (readable, sql) = (self.clone(), sql.to_owned());
        let rows = self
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
            .await?;
        from_rows(&rows)
    }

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
                        "column {} of {other} cannot be used here",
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
                "the table {} is not the one that was let be used",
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
                let version = self.find(&name).await.unwrap().unwrap().version;
                all.insert(name.clone(), Named::known(name, version));
            }
            self.only(all)
        }

        async fn count(&self, sql: &str) -> Result<usize, AnalyticsInfraError> {
            self.as_it_is().await.count(sql).await
        }

        async fn rows(&self, sql: &str) -> Result<Rows, AnalyticsInfraError> {
            self.as_it_is().await.rows(sql).await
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
        let to = folder.0.join("sets/days.lance").display().to_string();
        let mut days = Dataset::open(&to).await.unwrap();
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
        let to = folder.0.join("sets/days.lance").display().to_string();
        let mut days = Dataset::open(&to).await.unwrap();
        days.delete("year = 1900").await.unwrap();

        assert_eq!(first.count("select * from days").await.unwrap(), 1);
        let second = tables.only(days_in(2));
        assert_eq!(second.count("select * from days").await.unwrap(), 0);
        assert!(first.count("select * from weeks").await.is_err());
        let third = tables.only(days_in(3));
        assert!(third.count("select * from days").await.is_err());
        // Another name in the query than in the folder, and a table that is not the one meant.
        let mut other = days_in(1);
        let named = other.remove("days").unwrap();
        other.insert("of_1900".into(), named.clone());
        let renamed = tables.only(other);
        assert_eq!(renamed.count("select * from of_1900").await.unwrap(), 1);
        assert!(renamed.count("select * from days").await.is_err());
        let is_meant =
            Arc::new(|about: &HashMap<String, String>| about.contains_key("description"));
        let other = Named { is_meant, ..named };
        let other = tables.only([("days".into(), other)].into());
        let why = other.count("select * from days").await.unwrap_err();
        assert!(why.to_string().contains("not the one"), "{why}");
        let none = tables.only(HashMap::new());
        assert!(none.count("select * from days").await.is_err());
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
            let columns = all.columns(&format!("select a from {name}")).await.unwrap();
            let Values::Whole(values) = &columns[0].values else {
                unreachable!("whole numbers were kept")
            };
            assert!(values.len() == 3 && values.iter().all(|v| *v == values[0]));
        }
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
