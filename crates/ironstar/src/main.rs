//! Ironstar application entry point.
//!
//! This is the composition root where all dependencies are wired together.
//! The initialization sequence follows a deterministic order with proper
//! error handling at each step.
//!
//! # Startup sequence
//!
//! 1. Begin to send telemetry, if a collector is named
//! 2. Initialize tracing subscriber
//! 3. Load configuration from environment variables
//! 4. Create parent directories and open the database
//! 5. Run database migrations
//! 6. Load asset manifest (graceful fallback)
//! 7. Initialize Zenoh event bus (optional, graceful fallback)
//! 8. Open the folder with the tables (optional, graceful fallback)
//! 9. Construct AppState
//! 10. Compose router
//! 11. Listen
//! 12. Ask for the datasets that come with the program, if they are wanted, and carry on the
//!     workflows of the last program
//! 13. Serve, with graceful shutdown

// Whether a request can move between threads is asked through all layers of the database.
#![recursion_limit = "256"]

use axum::extract::{FromRef, State};
use axum::http::header;
use axum::response::IntoResponse;
use futures::{StreamExt, stream};
use ironstar::application::data::this_program;
use ironstar::application::ingestion::Ingestions;
use ironstar::application::runs::Runs;
use ironstar::application::workflows;
use ironstar::commands::{Command, Doing};
use ironstar::config::Config;
use ironstar::infrastructure::{AssetManifest, MIGRATIONS};
use ironstar::presentation::analytics::AnalyticsAppState;
use ironstar::presentation::app_router;
use ironstar::presentation::health::{self, HealthState};
use ironstar::presentation::layout::{look, say_on_every_page};
use ironstar::state::AppState;
use ironstar_analytics_infra::{Limits, Tables, Worker};
use ironstar_database::{Database, DatabaseError, commands, keep_name};
use ironstar_door::{Entrance, Local, Name, People, SignIn, own_pages_only};
use ironstar_event_bus::{ZenohEventBus, open_embedded_session};
use ironstar_telemetry::Telemetry;
use std::future::ready;
use std::path::Path;
use std::sync::Arc;
use tokio::net::TcpSocket;
use tokio::signal;
use tracing_subscriber::{Layer, layer::SubscriberExt, util::SubscriberInitExt};

/// Application startup errors.
///
/// These errors are fatal and prevent the application from starting.
#[derive(Debug, thiserror::Error)]
pub enum StartupError {
    #[error("Failed to create database directory: {0}")]
    CreateDir(#[from] std::io::Error),

    #[error("Failed to open the database: {0}")]
    Database(#[from] DatabaseError),

    #[error("{0}")]
    Setting(String),

    #[error("Failed to bind to address: {0}")]
    Bind(std::io::Error),

    #[error("Signing in: {0}")]
    SignIn(String),

    #[error("There is no command {0:?}, only copy, end-sessions, try and --local")]
    Command(std::ffi::OsString),

    #[error("Telemetry: {0}")]
    Telemetry(#[from] ironstar_telemetry::ExporterBuildError),

    #[error("The copy was not made: {0}")]
    Copy(String),

    #[error("This version cannot work with these data: {0}")]
    Try(String),
}

/// Has a running server make a copy beside the database, or makes it here when there is none.
async fn copy_beside(config: &Config) -> Result<String, StartupError> {
    let asked = commands::ask(&config.database, &Command::Copy).await;
    if let Some(copy) = asked.map_err(StartupError::Copy)? {
        return Ok(copy);
    }
    if !config.database.exists() {
        // Not made: an empty copy would look like a good one.
        let database = config.database.display();
        return Err(StartupError::Copy(format!("there is no {database}")));
    }
    let doing = Doing {
        // Without the migrations: a copy before an update must not change the original,
        // since the program of before refuses a newer file.
        database: Database::open(&config.database).await?,
        file: config.database.clone(),
    };
    let made = doing.do_it(Command::Copy).await;
    made.map_err(StartupError::Copy)
}

/// Makes a folder with those that lead to it, and waits until the disk has their names. Without them
/// it would not have what is put into the folder later, however long that waits.
fn make_folder(folder: &Path) -> std::io::Result<()> {
    let is_new = |f: &&Path| !f.as_os_str().is_empty() && !f.exists();
    let new: Vec<_> = folder.ancestors().filter(is_new).collect();
    std::fs::create_dir_all(folder)?;
    new.into_iter().try_for_each(keep_name)
}

/// Opens the database, makes it if there is none, and brings its tables up to date.
async fn open_database(config: &Config) -> Result<Database, StartupError> {
    if let Some(dir) = config.database.parent()
        && !dir.exists()
    {
        tracing::info!(path = %dir.display(), "Creating database directory");
        make_folder(dir)?;
    }
    let database = Database::open(&config.database).await?;
    database.bring_up_to_date(&MIGRATIONS).await?;
    tracing::info!(path = %config.database.display(), "Database is up to date");
    Ok(database)
}

/// Opens the folder with the tables. The program also goes on without.
async fn open_tables(folder: Option<&Path>) -> Option<Tables> {
    let Some(folder) = folder else {
        tracing::info!("IRONSTAR_DATA_DIR is not set, continuing without queries and charts");
        return None;
    };
    let tables = Tables::open(folder, Limits::default()).await;
    tables
        .inspect_err(|e| tracing::warn!(error = %e, "Continuing without queries and charts"))
        .ok()
}

/// With `--local` there is always a folder with tables, beside the database if none is named.
async fn tables_here(config: &Config) -> Option<Tables> {
    let beside = || config.database.with_file_name("tables");
    let folder = config.data_dir.clone().unwrap_or_else(beside);
    if let Err(e) = make_folder(&folder) {
        tracing::warn!(error = %e, path = %folder.display(), "Could not make the folder for tables");
    }
    open_tables(Some(&folder)).await
}

/// Copies the database, while a server may be running. The copy is one moment of it.
async fn copy_log(config: &Config) -> Result<(), StartupError> {
    let mut words = std::env::args_os().skip(2);
    let (Some(place), None) = (words.next(), words.next()) else {
        return Err(StartupError::Copy("usage: ironstar copy <new file>".into()));
    };
    let place = Path::new(&place);
    if place.exists() {
        let place = place.display();
        return Err(StartupError::Copy(format!("{place} exists already")));
    }
    let copy = copy_beside(config).await?;
    commands::take(copy.as_ref(), place).map_err(|e| StartupError::Copy(e.to_string()))?;
    tracing::info!(place = %place.display(), "Copied");
    Ok(())
}

/// After an older copy of the database was put back, somebody who has signed out since then
/// would be signed in again.
async fn end_sessions(config: &Config) -> Result<(), StartupError> {
    if !config.database.exists() {
        // It would make an empty one, and say that it has ended all sessions.
        let database = config.database.display();
        return Err(StartupError::SignIn(format!("there is no {database}")));
    }
    let people = People::new(&open_database(config).await?, None);
    let ended = people
        .end_all(chrono::Utc::now())
        .await
        .map_err(|e| StartupError::SignIn(e.to_string()))?;
    tracing::info!(ended, "Ended all sessions");
    Ok(())
}

/// Rust prints what `main` gives back as `{:?}`; this says it in the words for a person.
struct Said(StartupError);

impl std::fmt::Debug for Said {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.0, f)
    }
}

impl<E: Into<StartupError>> From<E> for Said {
    fn from(why: E) -> Self {
        Self(why.into())
    }
}

#[tokio::main]
async fn main() -> Result<(), Said> {
    // 1. to 3. Tracing first: reading the configuration warns of values it cannot use
    let telemetry = Telemetry::start("ironstar", ironstar::VERSION)?;
    let logged = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| "ironstar=debug".into());
    tracing_subscriber::registry()
        // On the log alone, so that a quiet log does not end the spans.
        .with(tracing_subscriber::fmt::layer().with_filter(logged))
        .with(telemetry.as_ref().map(Telemetry::layer))
        .init();
    let config = Config::from_env();

    let ended = run(&config).await;
    if let Some(telemetry) = telemetry {
        // It waits for its own threads.
        let _ = tokio::task::spawn_blocking(move || telemetry.stop()).await;
    }
    Ok(ended?)
}

/// The program, or the command that it was started with.
async fn run(config: &Config) -> Result<(), StartupError> {
    if std::env::var_os("IRONSTAR_DATABASE_URL").is_some() {
        // Without this the program would begin a new database somewhere else.
        let instead = "IRONSTAR_DATABASE_URL is now IRONSTAR_DATABASE, and names a file";
        return Err(StartupError::Setting(instead.into()));
    }

    let (mut local, mut only_try) = (false, false);
    let mut words = std::env::args_os().skip(1);
    if let Some(command) = words.next() {
        match (command.to_str(), words.next()) {
            (Some("copy"), _) => return copy_log(config).await,
            (Some("end-sessions"), None) => return end_sessions(config).await,
            (Some("try"), None) => only_try = true,
            (Some("try"), Some(how)) if how == "--local" => (local, only_try) = (true, true),
            (Some("--local"), None) => local = true,
            (_, more) => return Err(StartupError::Command(more.unwrap_or(command))),
        }
    }
    // Before anything is made: a service whose settings were not read must leave nothing behind.
    let comes_in = who_comes_in(config, local)?;

    tracing::info!(
        port = config.port,
        database = %config.database.display(),
        enable_zenoh = config.enable_zenoh,
        data_dir = ?config.data_dir,
        shutdown_timeout_secs = config.shutdown_timeout.as_secs(),
        "Starting ironstar"
    );

    if only_try && !config.database.exists() {
        // It would make an empty one, with which every version works.
        let database = config.database.display();
        return Err(StartupError::Try(format!("there is no {database}")));
    }

    // 4. and 5. Open the database
    let database = open_database(config).await?;

    if let Some(text) = &config.notice {
        say_on_every_page(text.clone());
    }

    // 6. Load asset manifest (graceful fallback)
    let assets = AssetManifest::load();
    if assets.is_empty() {
        tracing::warn!(
            "Asset manifest empty - frontend build may not have run. \
             Static assets will use fallback paths."
        );
    } else {
        tracing::debug!("Asset manifest loaded");
    }

    // 7. Initialize Zenoh event bus (optional)
    let event_bus = if config.enable_zenoh {
        match open_embedded_session().await {
            Ok(session) => {
                tracing::info!("Zenoh event bus initialized in embedded mode");
                Some(Arc::new(ZenohEventBus::new(Arc::new(session))))
            }
            Err(e) => {
                tracing::warn!(
                    error = %e,
                    "Failed to initialize Zenoh event bus, continuing without pub/sub"
                );
                None
            }
        }
    } else {
        tracing::info!("Zenoh event bus disabled by configuration");
        None
    };

    // 8. Open the folder with the tables (optional)
    let tables = if local {
        tables_here(config).await
    } else {
        open_tables(config.data_dir.as_deref()).await
    };
    if only_try && tables.is_none() && config.data_dir.is_some() {
        return Err(StartupError::Try("the tables cannot be opened".into()));
    }
    let doing = Doing {
        database: database.clone(),
        file: config.database.clone(),
    };

    // 9. Construct AppState
    let mut app_state = AppState::new(database.clone(), assets);
    if let Some(bus) = event_bus {
        app_state = app_state.with_event_bus(bus);
    }
    if let Some(tables) = tables {
        app_state = app_state.with_tables(tables);
    }
    app_state.worker = config.worker.clone().map(|program| Worker { program });

    let entrance = entrance(comes_in, &database)?;
    let own_name: Option<Arc<str>> = match &entrance {
        Entrance::SignIn(door) => door.host().map(Arc::from),
        Entrance::Local(_) => None,
    };

    // 10. Compose router
    let health = HealthState::from_ref(&app_state);
    let runs = Runs::from_ref(&app_state);
    let mut ingestions = Ingestions::from_ref(&app_state);
    let query_sessions = AnalyticsAppState::from_ref(&app_state).query_session_repo;
    let app = app_router(app_state, &entrance).layer(axum::middleware::from_fn_with_state(
        own_name,
        own_pages_only,
    ));

    if only_try {
        // What has not ended in the database is not carried on: that is work for the data that count.
        let answer = health::ready(State(health)).await.into_response();
        if !answer.status().is_success() {
            return Err(StartupError::Try("the event log cannot be read".into()));
        }
        tracing::info!("This version works with these data");
        return Ok(());
    }

    // 11. Start server with graceful shutdown
    let addr = config.socket_addr();
    tracing::info!(addr = %addr, "Listening");

    let socket = TcpSocket::new_v4().map_err(StartupError::Bind)?;
    socket.set_reuseaddr(true).map_err(StartupError::Bind)?;
    socket.bind(addr).map_err(StartupError::Bind)?;
    let listener = socket.listen(1024).map_err(StartupError::Bind)?;

    // Only now: a second start fails above, and the first one's query is still running.
    match ironstar::application::query_session::end_interrupted_query(query_sessions).await {
        Ok(true) => tracing::info!("Ended a query that was cut off when the program stopped"),
        Ok(false) => {}
        Err(e) => tracing::warn!(error = %e, "Could not end a query that was cut off"),
    }

    // The pages say that the datasets are being brought in, so these are asked for before the first
    // page is answered.
    ingestions.program = this_program()
        .await
        .inspect_err(|error| tracing::error!(error, "No dataset can be brought in"))
        .ok();
    if local || config.bundled_datasets {
        ingestions.ask().await;
    }
    // Whatever was asked for before goes on from here.
    let workflows = workflows::carry_on(runs, ingestions).await?;

    if let Err(e) = commands::remove_left_copies(&config.database) {
        tracing::error!(error = %e, "Could not remove leftover copies of the database");
    }

    // The commands ask here. Without it only they fail.
    let commands = match commands::listen(&config.database) {
        Ok(listener) => Some(tokio::spawn(commands::answer(listener, move |command| {
            let doing = doing.clone();
            async move { doing.do_it(command).await }
        }))),
        Err(e) => {
            tracing::error!(error = %e, "Commands such as `ironstar copy` cannot reach this server");
            None
        }
    };

    let served = serve_until(listener, app, shutdown_signal(), config.shutdown_timeout).await;
    if let Some(commands) = commands {
        commands.abort();
    }
    workflows.stop().await;
    served.map_err(StartupError::Bind)?;

    tracing::info!("Shutdown complete");
    Ok(())
}

/// Serves until `stop`, and then no longer than `limit`.
///
/// Requests that are being answered may finish within the limit. An open page
/// holds a stream of events that has no end, so without it the program would
/// run for as long as somebody has a page open.
async fn serve_until(
    listener: tokio::net::TcpListener,
    app: axum::Router,
    stop: impl Future<Output = ()> + Send + 'static,
    limit: std::time::Duration,
) -> std::io::Result<()> {
    let (stopping, stopped) = tokio::sync::oneshot::channel();
    let (end, ending) = tokio::sync::watch::channel(false);
    let app = app.layer(axum::middleware::map_response(move |answer| {
        end_with(answer, ending.clone())
    }));
    let server = axum::serve(listener, app).with_graceful_shutdown(async move {
        stop.await;
        tracing::info!(limit_secs = limit.as_secs(), "Waiting for open requests");
        let _ = end.send(true);
        let _ = stopping.send(());
    });
    tokio::select! {
        served = server => served,
        () = async {
            // The sender goes unused only if the server ends by itself.
            if stopped.await.is_err() {
                std::future::pending::<()>().await;
            }
            tokio::time::sleep(limit).await;
        } => {
            tracing::info!("Closing the requests that are still open");
            Ok(())
        }
    }
}

/// Breaks the stream of an open page when the program stops. The page asks again until the
/// program is back; by default Datastar would not after an orderly end.
async fn end_with(
    answer: axum::response::Response,
    mut ending: tokio::sync::watch::Receiver<bool>,
) -> axum::response::Response {
    let kind = answer.headers().get(header::CONTENT_TYPE);
    if !kind.is_some_and(|kind| kind.as_bytes().starts_with(b"text/event-stream")) {
        return answer;
    }
    answer.map(|body| {
        // Its own end is an orderly one.
        let own = body.into_data_stream().map(Some);
        let own = own.chain(stream::once(ready(None)));
        let stop = stream::once(async move {
            // The sender is gone only when the program has ended.
            let _ = ending.wait_for(|end| *end).await;
            Some(Err(axum::Error::new("the program stops")))
        });
        let both = stream::select(own, stop).take_while(|part| ready(part.is_some()));
        axum::body::Body::from_stream(both.filter_map(ready))
    })
}

/// Who may come in.
enum ComesIn {
    WhoSignsIn(SignIn),
    WhoeverIsHere(Local),
}

/// The settings for signing in, or `--local` in their place. Which of the two has to be said.
fn who_comes_in(config: &Config, local: bool) -> Result<ComesIn, StartupError> {
    let settings = SignIn::read("IRONSTAR", |name| std::env::var(name).ok());
    match (settings.map_err(StartupError::SignIn)?, local) {
        (Some(settings), false) => Ok(ComesIn::WhoSignsIn(settings)),
        (Some(_), true) => Err(StartupError::SignIn(
            "--local is for running without it, but its settings are given".into(),
        )),
        (None, false) => Err(StartupError::SignIn(
            "nothing says who may come in. Set IRONSTAR_ADDRESS, IRONSTAR_SIGN_IN_SERVER and what \
             belongs to them, or start `ironstar --local` to use it without signing in, on this \
             machine only"
                .into(),
        )),
        (None, true) => {
            let local = Local::at(config.host.into())
                .map_err(|e| StartupError::SignIn(format!("IRONSTAR_HOST with --local: {e}")))?;
            tracing::warn!("Nobody has to sign in: every request comes from the same person");
            Ok(ComesIn::WhoeverIsHere(local))
        }
    }
}

fn entrance(comes_in: ComesIn, database: &Database) -> Result<Entrance, StartupError> {
    let settings = match comes_in {
        ComesIn::WhoSignsIn(settings) => settings,
        ComesIn::WhoeverIsHere(local) => return Ok(Entrance::Local(local)),
    };
    let look = look(AssetManifest::load());
    let door = settings.door(database, Name::new("ironstar"), look, &[]);
    Ok(Entrance::SignIn(Arc::new(
        door.map_err(StartupError::SignIn)?,
    )))
}

/// Wait for shutdown signal (SIGINT or SIGTERM).
#[expect(clippy::expect_used, reason = "signal handlers must succeed or panic")]
async fn shutdown_signal() {
    let ctrl_c = async {
        signal::ctrl_c()
            .await
            .expect("failed to install Ctrl+C handler");
    };

    #[cfg(unix)]
    let terminate = async {
        signal::unix::signal(signal::unix::SignalKind::terminate())
            .expect("failed to install signal handler")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {
            tracing::info!("Received SIGINT, starting graceful shutdown");
        }
        () = terminate => {
            tracing::info!("Received SIGTERM, starting graceful shutdown");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// Asks for `/`, stops the server, and says whether it ended within the limit and what came.
    async fn stop_during(answer: axum::routing::MethodRouter, limit: Duration) -> (bool, String) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let app = axum::Router::new().route("/", answer);
        let server = tokio::spawn(serve_until(
            listener,
            app,
            async move { stopped.await.unwrap() },
            limit,
        ));

        let mut client = tokio::net::TcpStream::connect(address).await.unwrap();
        client
            .write_all(b"GET / HTTP/1.1\r\nhost: x\r\n\r\n")
            .await
            .unwrap();
        let mut got = vec![0; 1024];
        let head = client.peek(&mut got[..1]);
        let _ = tokio::time::timeout(Duration::from_millis(200), head).await;
        stop.send(()).unwrap();

        let ended = tokio::time::timeout(limit + Duration::from_secs(5), server)
            .await
            .is_ok();
        let n = tokio::time::timeout(Duration::from_secs(5), client.read(&mut got))
            .await
            .map_or(0, Result::unwrap_or_default);
        (ended, String::from_utf8_lossy(&got[..n]).into_owned())
    }

    #[tokio::test]
    async fn an_open_page_does_not_keep_the_program_running() {
        let page = axum::routing::get(|| async {
            axum::body::Body::from_stream(stream::pending::<
                Result<axum::body::Bytes, std::convert::Infallible>,
            >())
        });
        let (ended, _) = stop_during(page, Duration::from_millis(300)).await;
        assert!(ended);
    }

    #[tokio::test]
    async fn the_stream_of_a_page_breaks_at_once() {
        let page = axum::routing::get(|| async {
            let nothing =
                stream::pending::<Result<axum::response::sse::Event, std::convert::Infallible>>();
            axum::response::Sse::new(nothing)
        });
        let began = std::time::Instant::now();
        let (ended, got) = stop_during(page, Duration::from_secs(20)).await;
        assert!(ended && began.elapsed() < Duration::from_secs(5));
        // An orderly end of the stream is a chunk of length 0.
        assert!(got.contains("text/event-stream") && !got.ends_with("0\r\n\r\n"));
    }

    #[tokio::test]
    async fn a_short_stream_has_an_orderly_end() {
        let page = axum::routing::get(|| async {
            let one = axum::response::sse::Event::default().data("one");
            axum::response::Sse::new(stream::iter([Ok::<_, std::convert::Infallible>(one)]))
        });
        let (ended, got) = stop_during(page, Duration::from_secs(20)).await;
        assert!(
            ended && got.ends_with("data: one\n\n\r\n0\r\n\r\n"),
            "{got}"
        );
    }

    #[tokio::test]
    async fn a_request_that_ends_within_the_limit_is_answered() {
        let slow = axum::routing::get(|| async {
            tokio::time::sleep(Duration::from_millis(600)).await;
            "done"
        });
        let (ended, answer) = stop_during(slow, Duration::from_secs(20)).await;
        assert!(ended && answer.ends_with("done"), "{answer}");
    }
}
