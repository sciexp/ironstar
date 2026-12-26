//! What the command `ironstar copy` does.

use std::path::PathBuf;

use ironstar_database::Database;
use ironstar_database::commands::copy_beside;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub enum Command {
    /// Makes a copy beside the database. Whoever asked takes it away.
    Copy,
}

/// Those who can do a command: the server, or the command itself.
#[derive(Clone)]
pub struct Doing {
    pub database: Database,
    pub file: PathBuf,
}

impl Doing {
    /// Answers with the place of the copy.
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
        }
    }
}
