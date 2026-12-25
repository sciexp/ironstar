//! The data that may be used, from the log.

use ironstar_event_store::{EventStoreError, SqliteEventRepository};
use ironstar_run::{Allow, DataRef, MayBeUsed, usable};

use crate::infrastructure::analytics::{Readable, Tables};

pub type DataLog = SqliteEventRepository<Allow, MayBeUsed>;

/// Every version that may be used, in the order in which they were let be used.
///
/// # Errors
///
/// When the log cannot be read.
pub async fn usable_data(log: &DataLog) -> Result<Vec<(DataRef, MayBeUsed)>, EventStoreError> {
    // Data belong to no person.
    let events = log.all("Data").await?;
    Ok(usable(events.into_iter().map(|(event, _)| event)))
}

/// What a query may read: of each data set the newest version that may be used. The table has
/// the name of its data set, and the log says which version of the table it is.
///
/// # Errors
///
/// When the log cannot be read.
pub async fn readable(tables: &Tables, log: &DataLog) -> Result<Readable, EventStoreError> {
    let newest = usable_data(log).await?;
    Ok(tables.only(
        newest
            .into_iter()
            .map(|(name, what)| (name.data.0, what.table))
            .collect(),
    ))
}
