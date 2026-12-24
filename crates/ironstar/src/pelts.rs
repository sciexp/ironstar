//! `ironstar pelts FILE WHOM` makes a table of a file with the counted pelts.
//!
//! The numbers are not part of ironstar, because neither file states terms for them.

use std::collections::HashMap;
use std::path::Path;

use ironstar_predator_prey::{
    PeltYear, YEARS_21, YEARS_91, years_21, years_21_file, years_91, years_91_file,
};
use ironstar_run::{Cell, DataSet, Download, InUnit, Licence, accept};

use crate::infrastructure::analytics::{NewColumn, Tables, Values};

/// Reads the file, checks it against the two that are known, and makes its table. `whom` is
/// asked when something is wrong with the data. Answers with the name of the table.
///
/// # Errors
///
/// When the file is another one or cannot be read, or its table exists.
pub async fn keep(tables: &Tables, file: &Path, whom: &str) -> Result<&'static str, String> {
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
    let (about, columns) = table(&set)?;
    tables
        .create(name, about, columns)
        .await
        .map_err(|e| e.to_string())?;
    Ok(name)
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
