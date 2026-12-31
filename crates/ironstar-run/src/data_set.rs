use crate::description::{Description, Lacking, Layout, SourceFile};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fmt::{self, Debug, Display},
    hash::Hash,
};

/// One value of a table, or the reason why there is none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Cell<Why, Value> {
    Value(Value),
    Missing(Why),
}

/// Why a file cannot be read as this kind of table.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Unreadable {
    #[error("no column {0}")]
    NoColumn(String),
    #[error("line {line}: {text}")]
    Cell { line: usize, text: String },
}

/// What an application says about one kind of table.
pub trait Shape {
    type Row;
    type Key: Clone + Eq + Hash + Display + Debug;
    fn layout(&self) -> Layout;
    fn key(&self, row: &Self::Row) -> Self::Key;
    /// Exactly the rows that must be there, where that is known beforehand.
    fn expected(&self) -> Option<Vec<Self::Key>>;
    /// From the texts of the files, in their order.
    fn read(&self, texts: &[&str]) -> Result<Vec<Self::Row>, Unreadable>;
}

/// A file as it arrived. Its checksum is computed from it and cannot be stated.
#[derive(Clone, Debug)]
pub struct Download {
    checksum: String,
    text: String,
}

impl Download {
    #[must_use]
    pub fn new(text: String) -> Self {
        let checksum = Sha256::digest(text.as_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        Self { checksum, text }
    }

    #[must_use]
    pub fn checksum(&self) -> &str {
        &self.checksum
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused<Key> {
    Lacking(Vec<Lacking>),
    /// Not the files that were described.
    OtherFiles,
    Unreadable(Unreadable),
    Twice(Vec<Key>),
    LeftOut(Vec<Key>),
    NotExpected(Vec<Key>),
}

fn listed(items: &[impl Display]) -> String {
    items
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

impl<Key: Display> Display for Refused<Key> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Lacking(facts) => write!(f, "not known: {}", listed(facts)),
            Self::OtherFiles => write!(
                f,
                "the files differ from the description in number, order or checksum"
            ),
            Self::Unreadable(why) => write!(f, "cannot be read, {why}"),
            Self::Twice(keys) => write!(f, "there twice: {}", listed(keys)),
            Self::LeftOut(keys) => write!(f, "left out: {}", listed(keys)),
            Self::NotExpected(keys) => write!(f, "not expected: {}", listed(keys)),
        }
    }
}

impl<Key: Debug + Display> std::error::Error for Refused<Key> {}

/// Rows that passed every check, with everything known about them. Only [`accept`] makes one.
#[derive(Clone, Debug)]
pub struct DataSet<Row> {
    description: Description,
    rows: Vec<Row>,
}

impl<Row> DataSet<Row> {
    #[must_use]
    pub fn description(&self) -> &Description {
        &self.description
    }

    #[must_use]
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }
}

/// The only way to make a data set from files.
pub fn accept<S: Shape>(
    shape: &S,
    owner: String,
    files: Vec<SourceFile>,
    arrived: &[Download],
) -> Result<DataSet<S::Row>, Refused<S::Key>> {
    let description = Description {
        owner,
        files,
        layout: shape.layout(),
    };
    let lacks = description.lacks();
    if !lacks.is_empty() {
        return Err(Refused::Lacking(lacks));
    }
    if !arrived
        .iter()
        .map(|a| &a.checksum)
        .eq(description.files.iter().map(|f| &f.checksum))
    {
        return Err(Refused::OtherFiles);
    }
    let texts: Vec<&str> = arrived.iter().map(|a| a.text.as_str()).collect();
    let rows = shape.read(&texts).map_err(Refused::Unreadable)?;

    let keys: Vec<S::Key> = rows.iter().map(|row| shape.key(row)).collect();
    let mut seen: HashMap<&S::Key, usize> = HashMap::with_capacity(keys.len());
    for key in &keys {
        *seen.entry(key).or_default() += 1;
    }
    let mut named = HashSet::new();
    let twice: Vec<_> = keys
        .iter()
        .filter(|&key| seen.get(key).is_some_and(|count| *count > 1) && named.insert(key))
        .cloned()
        .collect();
    if !twice.is_empty() {
        return Err(Refused::Twice(twice));
    }
    if let Some(mut expected) = shape.expected() {
        let known: HashSet<S::Key> = expected.iter().cloned().collect();
        expected.retain(|key| !seen.contains_key(key));
        if !expected.is_empty() {
            return Err(Refused::LeftOut(expected));
        }
        let beyond: Vec<_> = keys
            .into_iter()
            .filter(|key| !known.contains(key))
            .collect();
        if !beyond.is_empty() {
            return Err(Refused::NotExpected(beyond));
        }
    }
    Ok(DataSet { description, rows })
}
