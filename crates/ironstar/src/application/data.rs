//! The data that may be used, from the log.

use ironstar_event_store::{EventRepository, EventStoreError};
use ironstar_run::{Allow, DataRef, MayBeUsed, usable};

use crate::infrastructure::analytics::{Readable, Tables};

pub type DataLog = EventRepository<Allow, MayBeUsed>;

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

#[cfg(test)]
#[expect(clippy::expect_used, reason = "tests")]
pub mod tests {
    use ironstar_predator_prey::{pelt_layout, years_21_file};

    /// Writes into the log what the command for the pelts would, for a table of any content.
    pub async fn let_be_used(database: &ironstar_database::Database, name: &str, table: u64) {
        let description = serde_json::json!({
            "owner": "somebody",
            "files": [years_21_file()],
            "layout": pelt_layout(),
        });
        let event = serde_json::json!({
            "type": "MayBeUsed", "data": name, "table": table, "description": description,
        });
        let insert =
            "INSERT INTO events (event_id, aggregate_type, aggregate_id, event_type, payload)
             VALUES (?, 'Data', ?, 'MayBeUsed', ?)";
        let id = uuid::Uuid::new_v4().to_string();
        database
            .change(insert, (id, name, event.to_string()))
            .await
            .expect("the log");
    }
}
