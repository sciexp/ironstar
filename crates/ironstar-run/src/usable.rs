use crate::data_set::DataSet;
use crate::description::Description;
use ironstar_core::{Decider, DeciderType, EventType, Identifier, IsFinal};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::convert::Infallible;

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

/// This version may be used. `table` is the version that the store of tables gave when the
/// rows were written, before this was saved.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub struct MayBeUsed {
    pub data: DataSetId,
    pub description: Description,
    pub table: u64,
}

/// A data set may be used from now on. The command is made from the data set itself, so there
/// is none for data that were refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Allow(MayBeUsed);

impl Allow {
    #[must_use]
    pub fn new<Row>(data: DataSetId, set: &DataSet<Row>, table: u64) -> Self {
        Self(MayBeUsed {
            data,
            description: set.description().clone(),
            table,
        })
    }
}

/// The state is the newest version. The same once more is no new version.
#[must_use]
pub fn allow_decider<'a>() -> Decider<'a, Allow, Option<MayBeUsed>, MayBeUsed, Infallible> {
    Decider {
        decide: Box::new(|Allow(event), newest| {
            Ok(if newest.as_ref() == Some(event) {
                vec![]
            } else {
                vec![event.clone()]
            })
        }),
        evolve: Box::new(|_, event| Some(event.clone())),
        initial_state: Box::new(|| None),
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
