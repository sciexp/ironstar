//! What the commands `ironstar copy` and `ironstar pelts` do.

use std::path::PathBuf;

use ironstar_database::Database;
use ironstar_database::commands::copy_beside;
use serde::{Deserialize, Serialize};

use crate::application::data::DataLog;
use crate::infrastructure::analytics::Tables;

#[derive(Debug, Serialize, Deserialize)]
pub enum Command {
    /// Makes a copy beside the database. Whoever asked takes it away.
    Copy,
    /// The text of a file with pelts, what the file is called, and whom to ask about it.
    Pelts {
        text: String,
        file: String,
        whom: String,
    },
}

/// Those who can do a command: the server, or the command itself.
#[derive(Clone)]
pub struct Doing {
    pub database: Database,
    pub file: PathBuf,
    pub tables: Option<Tables>,
}

impl Doing {
    /// Answers with the place of the copy, or the name of the data.
    ///
    /// # Errors
    ///
    /// Says why it was not done.
    pub async fn do_it(&self, command: Command) -> Result<String, String> {
        match command {
            Command::Copy => {
                let made = copy_beside(&self.database, &self.file).await;
                Ok(made.map_err(|e| e.to_string())?.display().to_string())
            }
            Command::Pelts { text, file, whom } => {
                let tables = self.tables.as_ref();
                let tables = tables.ok_or("there is no folder with tables: IRONSTAR_DATA_DIR")?;
                let log = DataLog::new(self.database.clone());
                let name = crate::pelts::keep(tables, &log, &file, text, &whom).await?;
                Ok(name.to_owned())
            }
        }
    }
}
