use crate::data_set::DataSet;
use crate::description::Description;
use ironstar_core::{Decider, DeciderType, EventType, Identifier, IsFinal};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// By which a data set is known, whatever its version.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DataSetId(pub String);

/// One version of one data set. Analyses and results name their data by it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DataRef {
    pub data: DataSetId,
    pub version: u64,
}

impl DataRef {
    /// How the table of this version is called: `days-2`. No number has a hyphen, so two versions
    /// never share a name.
    #[must_use]
    pub fn table_name(&self) -> String {
        format!("{}-{}", self.data.0, self.version)
    }
}

/// Where the rows of a version are.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableRef {
    /// As [`DataRef::table_name`] says. It is written down, so that other names can come later.
    pub name: String,
    /// The one that the store of tables gave when the rows were written. What somebody adds to the
    /// table by hand has a later one, and is not read.
    pub version: u64,
}

/// This version may be used. Its table was written before this was saved, and is never written
/// again.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub struct MayBeUsed {
    pub data: DataSetId,
    pub description: Description,
    pub table: TableRef,
    /// SHA-256 of the program that read the files, as 64 hexadecimal digits. Two versions of the
    /// same files differ by it when that program was corrected.
    pub read_by: String,
}

/// A data set may be used from now on. The command is made from the data set itself, so there
/// is none for data that were refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Allow(MayBeUsed);

impl Allow {
    #[must_use]
    pub fn new<Row>(data: DataSetId, set: &DataSet<Row>, table: TableRef, read_by: String) -> Self {
        Self(MayBeUsed {
            data,
            description: set.description().clone(),
            table,
            read_by,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AllowRefusal {
    /// A new version has a table of its own, called after its place in the log.
    #[error("the next version has the table {needed}, and not {given}")]
    OtherTable { needed: String, given: String },
}

/// The state is how many versions there are. The table of the newest once more is no new version.
/// Whoever gives the command compares the rows of the newest table before.
#[must_use]
pub fn allow_decider<'a>() -> Decider<'a, Allow, u64, MayBeUsed, AllowRefusal> {
    Decider {
        decide: Box::new(|Allow(event), many| {
            let of = |version| {
                let data = event.data.clone();
                DataRef { data, version }.table_name()
            };
            let (newest, next) = (of(*many), of(many + 1));
            if *many != 0 && event.table.name == newest {
                Ok(vec![])
            } else if event.table.name == next {
                Ok(vec![event.clone()])
            } else {
                Err(AllowRefusal::OtherTable {
                    needed: next,
                    given: event.table.name.clone(),
                })
            }
        }),
        evolve: Box::new(|many, _| many + 1),
        initial_state: Box::new(|| 0),
    }
}

/// The versions that may be used, from the log. The version of a data set is its place among
/// its own events: 1, 2, 3. An older version is still usable when a new one comes. One that is
/// not completely described never counts, whoever wrote it.
pub fn usable(log: impl IntoIterator<Item = MayBeUsed>) -> Vec<(DataRef, MayBeUsed)> {
    let mut versions: HashMap<DataSetId, u64> = HashMap::new();
    log.into_iter()
        .filter_map(|event| {
            let version = versions.entry(event.data.clone()).or_default();
            *version += 1;
            let name = DataRef {
                data: event.data.clone(),
                version: *version,
            };
            event
                .description
                .lacks()
                .is_empty()
                .then_some((name, event))
        })
        .collect()
}

impl Identifier for Allow {
    fn identifier(&self) -> String {
        self.0.identifier()
    }
}

impl Identifier for MayBeUsed {
    fn identifier(&self) -> String {
        self.data.0.clone()
    }
}

impl DeciderType for Allow {
    fn decider_type(&self) -> String {
        self.0.decider_type()
    }
}

impl DeciderType for MayBeUsed {
    fn decider_type(&self) -> String {
        "Data".to_owned()
    }
}

impl EventType for MayBeUsed {
    fn event_type(&self) -> String {
        "MayBeUsed".to_owned()
    }
}

/// A new version can always follow.
impl IsFinal for MayBeUsed {
    fn is_final(&self) -> bool {
        false
    }
}
