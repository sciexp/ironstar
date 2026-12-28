//! Brings a small table into ironstar, as an application brings in its own:
//!
//! ```sh
//! IRONSTAR_DATA_DIR=data/tables cargo run --example first_table <whom to ask about the data>
//! ```
//!
//! It takes the same settings as ironstar, which must not be running, because only one program
//! has the database open. A second run with the same argument leaves everything as it is.

#[path = "../tests/all/days.rs"]
mod days;

use std::process::ExitCode;

use ironstar::application::data::{DataLog, let_be_used};
use ironstar::config::Config;
use ironstar::infrastructure::MIGRATIONS;
use ironstar_analytics_infra::{Limits, Tables};
use ironstar_database::Database;

#[tokio::main]
#[expect(clippy::print_stderr, reason = "a refusal is a sentence for a person")]
async fn main() -> ExitCode {
    match bring_in().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(refused) => {
            eprintln!("{refused}");
            ExitCode::FAILURE
        }
    }
}

#[expect(clippy::print_stdout, reason = "this is what it is for")]
async fn bring_in() -> Result<(), Box<dyn std::error::Error>> {
    let whom = std::env::args().nth(1);
    let whom = whom.ok_or("name somebody to ask about the data")?;
    let config = Config::from_env();
    let folder = config.data_dir.ok_or("IRONSTAR_DATA_DIR names no folder")?;
    std::fs::create_dir_all(&folder)?;
    if let Some(beside) = config.database.parent() {
        std::fs::create_dir_all(beside)?;
    }
    let database = Database::open(&config.database).await?;
    database.bring_up_to_date(&MIGRATIONS).await?;
    let tables = Tables::open(&folder, Limits::default()).await?;

    let set = days::days(&whom)?;
    let log = DataLog::new(database);
    let version = let_be_used(&tables, &log, days::DAYS, &set).await?.version;
    println!("{}, version {version}, may be used", days::DAYS);
    Ok(())
}
