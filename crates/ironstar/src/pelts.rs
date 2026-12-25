//! `ironstar pelts FILE WHOM` makes a table of a file with the counted pelts, and writes into
//! the log that it may be used.
//!
//! The numbers are not part of ironstar, because neither file states terms for them.

use std::collections::HashMap;
use std::path::Path;

use ironstar_event_store::SqliteEventRepository;
use ironstar_predator_prey::{
    PeltYear, YEARS_21, YEARS_91, years_21, years_21_file, years_91, years_91_file,
};
use ironstar_run::{
    Allow, Cell, DataSet, DataSetId, Download, InUnit, Licence, MayBeUsed, accept, allow_decider,
};

use crate::infrastructure::analytics::{NewColumn, Tables, Values};

/// Reads the file, checks it against the two that are known, makes its table, and lets it be
/// used. `whom` is asked when something is wrong with the data. Answers with its name.
///
/// The table comes first and the log second. If the program ends between them, no query reads
/// the table, and the same command once more finds it and goes on.
///
/// # Errors
///
/// When the file is another one or cannot be read, or there is a table of its name of which
/// something else is said.
pub async fn keep(
    tables: &Tables,
    log: &SqliteEventRepository<Allow, MayBeUsed>,
    file: &Path,
    whom: &str,
) -> Result<&'static str, String> {
    let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let arrived = [Download::new(text)];
    let known = [
        (YEARS_21, years_21(), years_21_file()),
        (YEARS_91, years_91(), years_91_file()),
    ];
    let Some((name, shape, source)) = known
        .into_iter()
        .find(|(_, _, source)| arrived.iter().all(|a| a.checksum() == source.checksum))
    else {
        return Err(format!(
            "{} is neither of these files: {}; {}",
            file.display(),
            years_21_file().origin,
            years_91_file().origin
        ));
    };
    let set = accept(&shape, whom.to_owned(), vec![source], &arrived)
        .map_err(|refused| format!("{refused:?}"))?;
    let_be_used(tables, log, name, &set).await?;
    Ok(name)
}

async fn let_be_used(
    tables: &Tables,
    log: &SqliteEventRepository<Allow, MayBeUsed>,
    name: &str,
    set: &DataSet<PeltYear>,
) -> Result<(), String> {
    let (about, columns) = table(set)?;
    let version = match tables.find(name).await.map_err(|e| e.to_string())? {
        None => tables.create(name, about, columns).await,
        Some(there)
            if there.about == about
                && there.columns.iter().eq(&columns
                    .iter()
                    .map(|c| (c.name.clone(), c.about.clone()))
                    .collect::<Vec<_>>()) =>
        {
            Ok(there.version)
        }
        Some(there) => {
            return Err(format!(
                "there is a table {name} already, and something else is said about it: {:?}",
                there.about
            ));
        }
    };
    let allow = Allow::new(
        DataSetId(name.to_owned()),
        set,
        version.map_err(|e| e.to_string())?,
    );
    log.give(&allow_decider(), name, &allow)
        .await
        .map_err(|e| format!("the table {name} is there, but not in the log: {e}"))?;
    Ok(())
}

/// What is said about the set stands with the table, and about a column with the column.
fn table(set: &DataSet<PeltYear>) -> Result<(HashMap<String, String>, Vec<NewColumn>), String> {
    let description = set.description();
    let mut about = HashMap::from([("owner".to_owned(), description.owner.clone())]);
    for file in &description.files {
        about.insert("origin".to_owned(), file.origin.clone());
        about.insert("sha256".to_owned(), file.checksum.clone());
        let licence = match &file.licence {
            Some(Licence::Stated(terms)) => terms.as_str(),
            Some(Licence::NoneStated) => "none stated",
            None => "not looked at",
        };
        about.insert("licence".to_owned(), licence.to_owned());
        if let Some(day) = file.downloaded {
            let day = format!("{:04}-{:02}-{:02}", day.year, day.month, day.day);
            about.insert("downloaded".to_owned(), day);
        }
    }
    let decimal = |pelts: fn(&PeltYear) -> &ironstar_predator_prey::Pelts| {
        let value = |row| match pelts(row) {
            Cell::Value(count) => Some(count.get()),
            Cell::Missing(_) => None,
        };
        Values::Decimal(set.rows().iter().map(value).collect())
    };
    let values = |name: &str| match name {
        "year" => Ok(Values::Whole(set.rows().iter().map(|r| r.year).collect())),
        "hare" => Ok(decimal(|r| &r.hare)),
        "lynx" => Ok(decimal(|r| &r.lynx)),
        _ => Err(format!("no values for the column {name}")),
    };
    let columns = description.layout.columns.iter().map(|column| {
        let mut about = HashMap::from([("meaning".to_owned(), column.meaning.clone())]);
        if let Some(InUnit::Unit(unit)) = &column.unit {
            about.insert("unit".to_owned(), unit.clone());
        }
        Ok(NewColumn {
            name: column.name.clone(),
            about,
            values: values(&column.name)?,
        })
    });
    let columns = columns.collect::<Result<_, String>>()?;
    Ok((about, columns))
}

#[cfg(test)]
#[expect(clippy::expect_used, reason = "tests")]
mod tests {
    use super::*;
    use crate::infrastructure::EVENTS_MIGRATION_SQL;
    use crate::infrastructure::analytics::Limits;
    use ironstar_predator_prey::{PeltShape, read_named};
    use ironstar_run::usable;
    use sqlx::sqlite::SqlitePoolOptions;

    fn invented(whom: &str) -> DataSet<PeltYear> {
        let shape = PeltShape {
            first: 1901,
            last: 1902,
            marks: &[],
            read: read_named,
        };
        let arrived = [Download::new(
            "Year, Lynx, Hare\n1901, 1, 2\n1902, 3, 4\n".into(),
        )];
        let mut source = years_21_file();
        source.checksum = arrived[0].checksum().to_owned();
        accept(&shape, whom.to_owned(), vec![source], &arrived).expect("a set")
    }

    #[tokio::test]
    async fn a_table_is_let_be_used_once_and_after_a_crash() {
        let folder = std::env::temp_dir().join(format!("ironstar-pelts-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a folder");
        let tables = Tables::open(&folder, Limits::default())
            .await
            .expect("tables");
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .expect("a log");
        let log = SqliteEventRepository::new(pool.clone());
        let may = async || {
            let events = log.all("Data").await.expect("the log");
            usable(events.into_iter().map(|(event, _)| event))
                .iter()
                .map(|(name, what)| (name.data.0.clone(), name.version, what.table))
                .collect::<Vec<_>>()
        };

        // The table is made, and the log cannot be written.
        let set = invented("ada");
        let_be_used(&tables, &log, "pelts", &set)
            .await
            .expect_err("no log yet");
        assert_eq!(tables.names().await.expect("names"), ["pelts"]);
        sqlx::raw_sql(EVENTS_MIGRATION_SQL)
            .execute(&pool)
            .await
            .expect("the log");
        assert!(may().await.is_empty());

        for _ in 0..2 {
            let_be_used(&tables, &log, "pelts", &set)
                .await
                .expect("the same command");
            assert_eq!(may().await, [("pelts".to_owned(), 1, 1)]);
        }
        // Another one answers for it than the table says.
        let why = let_be_used(&tables, &log, "pelts", &invented("bob"))
            .await
            .expect_err("something else");
        assert!(why.contains("ada"), "{why}");
        assert_eq!(may().await.len(), 1);
        std::fs::remove_dir_all(&folder).expect("clean");
    }
}
