//! Ironstar application entry point.
//!
//! This is the composition root where all dependencies are wired together.
//! The initialization sequence follows a deterministic order with proper
//! error handling at each step.
//!
//! # Startup sequence
//!
//! 1. Load configuration from environment variables
//! 2. Initialize tracing subscriber
//! 3. Begin to send telemetry, if a collector is named
//! 4. Create parent directories and open the database
//! 5. Run database migrations
//! 6. Load asset manifest (graceful fallback)
//! 7. Initialize Zenoh event bus (optional, graceful fallback)
//! 8. Open the folder with the tables (optional, graceful fallback)
//! 9. Construct AppState
//! 10. Compose router
//! 11. Start server with graceful shutdown

use axum::extract::FromRef;
use axum::http::header;
use futures::{StreamExt, stream};
use ironstar::application::runs::Runs;
use ironstar::commands::{Command, Doing};
use ironstar::config::{Config, SignIn};
use ironstar::domain::session::{Account, Trusted};
use ironstar::infrastructure::analytics::{Limits, Tables, Worker};
use ironstar::infrastructure::{AssetManifest, ZenohEventBus, open_embedded_session};
use ironstar::infrastructure::{MIGRATIONS, Telemetry};
use ironstar::presentation::analytics::AnalyticsAppState;
use ironstar::presentation::app_router;
use ironstar::presentation::layout::look;
use ironstar::state::AppState;
use ironstar_database::commands;
use ironstar_database::{Database, DatabaseError};
use ironstar_door::{Door, Entrance, Local, Name, People, SignInServer, own_pages_only};
use std::future::ready;
use std::sync::Arc;
use tokio::net::TcpSocket;
use tokio::signal;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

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

    #[error("Failed to make the table: {0}")]
    Pelts(String),

    #[error("Failed to bind to address: {0}")]
    Bind(std::io::Error),

    #[error("Signing in: {0}")]
    SignIn(String),

    #[error("There is no command {0:?}, only pelts, copy and end-sessions")]
    Command(std::ffi::OsString),

    #[error("Telemetry: {0}")]
    Telemetry(#[from] opentelemetry_otlp::ExporterBuildError),

    #[error("The copy was not made: {0}")]
    Copy(String),
}

async fn make_pelts(config: &Config) -> Result<(), StartupError> {
    let mut words = std::env::args_os().skip(2);
    let (Some(file), Some(whom), None) = (words.next(), words.next(), words.next()) else {
        return Err(StartupError::Pelts(
            "ironstar pelts <file> <whom to ask about the data>".into(),
        ));
    };
    let file = file.display().to_string();
    let text =
        std::fs::read_to_string(&file).map_err(|e| StartupError::Pelts(format!("{file}: {e}")))?;
    let whom = whom.to_string_lossy().into_owned();
    let command = Command::Pelts { text, file, whom };
    let name = do_or_ask(config, command)
        .await?
        .map_err(StartupError::Pelts)?;
    tracing::info!(name, "May be used");
    Ok(())
}

/// Has a running server do it, or does it here when there is none.
async fn do_or_ask(
    config: &Config,
    command: Command,
) -> Result<Result<String, String>, StartupError> {
    match commands::ask(&config.database, &command).await {
        Ok(Some(done)) => return Ok(Ok(done)),
        Ok(None) => {}
        Err(why) => return Ok(Err(why)),
    }
    if matches!(command, Command::Copy) && !config.database.exists() {
        // Not made: an empty copy would look like a good one.
        return Ok(Err(format!("there is no {}", config.database.display())));
    }
    let doing = Doing {
        database: open_database(config).await?,
        file: config.database.clone(),
        tables: open_tables(config).await,
    };
    Ok(doing.do_it(command).await)
}

/// Opens the database, makes it if there is none, and brings its tables up to date.
async fn open_database(config: &Config) -> Result<Database, StartupError> {
    if let Some(dir) = config.database.parent()
        && !dir.exists()
    {
        tracing::info!(path = %dir.display(), "Creating database directory");
        std::fs::create_dir_all(dir)?;
    }
    let database = Database::open(&config.database).await?;
    database.bring_up_to_date(&MIGRATIONS).await?;
    tracing::info!(path = %config.database.display(), "Database is up to date");
    Ok(database)
}

/// Opens the folder with the tables. The program also goes on without.
async fn open_tables(config: &Config) -> Option<Tables> {
    let Some(folder) = &config.data_dir else {
        tracing::info!("IRONSTAR_DATA_DIR is not set, continuing without queries and charts");
        return None;
    };
    let tables = Tables::open(folder, Limits::default()).await;
    tables
        .inspect_err(|e| tracing::warn!(error = %e, "Continuing without queries and charts"))
        .ok()
}

/// Copies the database, while a server may be running. The copy is one moment of it.
async fn copy_log(config: &Config) -> Result<(), StartupError> {
    let mut words = std::env::args_os().skip(2);
    let (Some(place), None) = (words.next(), words.next()) else {
        return Err(StartupError::Copy("ironstar copy <new file>".into()));
    };
    let place = std::path::Path::new(&place);
    if place.exists() {
        let place = place.display();
        return Err(StartupError::Copy(format!("{place} exists already")));
    }
    let copy = do_or_ask(config, Command::Copy)
        .await?
        .map_err(StartupError::Copy)?;
    commands::take(copy.as_ref(), place).map_err(|e| StartupError::Copy(e.to_string()))?;
    tracing::info!(place = %place.display(), "Copied");
    Ok(())
}

/// After an older copy of the database was put back, somebody who has signed out since then
/// would be signed in again.
async fn end_sessions(config: &Config) -> Result<(), StartupError> {
    let people = People::new(&open_database(config).await?, None);
    let ended = people
        .end_all(chrono::Utc::now())
        .await
        .map_err(|e| StartupError::SignIn(e.to_string()))?;
    tracing::info!(ended, "Ended all sessions");
    Ok(())
}

#[tokio::main]
async fn main() -> Result<(), StartupError> {
    // 1. Load configuration
    let config = Config::from_env();

    // 2. Initialize tracing and telemetry
    let telemetry = Telemetry::start()?;
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "ironstar=debug,tower_http=debug".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .with(telemetry.as_ref().map(Telemetry::layer))
        .init();

    let ended = run(&config).await;
    if let Some(telemetry) = telemetry {
        // It waits for its own threads.
        let _ = tokio::task::spawn_blocking(move || telemetry.stop()).await;
    }
    ended
}

/// The program, or the command that it was started with.
async fn run(config: &Config) -> Result<(), StartupError> {
    for gone in [
        "IRONSTAR_ENABLE_ANALYTICS",
        "IRONSTAR_ANALYTICS_PATH",
        "IRONSTAR_ANALYTICS_NUM_CONNS",
    ] {
        if std::env::var_os(gone).is_some() {
            tracing::warn!("{gone} has no effect any more: IRONSTAR_DATA_DIR names the tables");
        }
    }

    if std::env::var_os("IRONSTAR_DATABASE_URL").is_some() {
        // Without this the program would begin a new database somewhere else.
        let instead = "IRONSTAR_DATABASE_URL is now IRONSTAR_DATABASE, and names a file";
        return Err(StartupError::Setting(instead.into()));
    }

    if let Some(command) = std::env::args_os().nth(1) {
        return match command.to_str() {
            Some("pelts") => make_pelts(config).await,
            Some("copy") => copy_log(config).await,
            Some("end-sessions") => end_sessions(config).await,
            _ => Err(StartupError::Command(command)),
        };
    }

    tracing::info!(
        port = config.port,
        database = %config.database.display(),
        enable_zenoh = config.enable_zenoh,
        data_dir = ?config.data_dir,
        shutdown_timeout_secs = config.shutdown_timeout.as_secs(),
        "Starting ironstar"
    );

    // 4. and 5. Open the database
    let database = open_database(config).await?;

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
    let tables = open_tables(config).await;
    let doing = Doing {
        database: database.clone(),
        file: config.database.clone(),
        tables: tables.clone(),
    };

    // 9. Construct AppState
    let mut app_state = AppState::new(database.clone(), assets);
    if let Some(bus) = event_bus {
        app_state = app_state.with_event_bus(bus);
    }
    if let Some(tables) = tables {
        app_state = app_state.with_tables(tables);
    }
    app_state.fit = config.fit.clone().map(|program| Worker { program });

    let entrance = entrance(config, &database)?;
    let own_name: Option<Arc<str>> = match &entrance {
        Entrance::SignIn(door) => door.address.split_once("://").map(|(_, name)| name.into()),
        Entrance::Local(_) => None,
    };

    // 10. Compose router
    let runs = Runs::from_ref(&app_state);
    let query_sessions = AnalyticsAppState::from_ref(&app_state).query_session_repo;
    let app = app_router(app_state, &entrance).layer(axum::middleware::from_fn_with_state(
        own_name,
        own_pages_only,
    ));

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

    // Runs that were asked for before go on from here.
    let runs = runs.carry_on().await?;

    if let Err(e) = commands::remove_left_copies(&config.database) {
        tracing::error!(error = %e, "Copies that nobody took are still there");
    }

    // The commands ask here. Without it only they fail.
    let commands = match commands::listen(&config.database) {
        Ok(listener) => Some(tokio::spawn(commands::answer(listener, move |command| {
            let doing = doing.clone();
            async move { doing.do_it(command).await }
        }))),
        Err(e) => {
            tracing::error!(error = %e, "Commands cannot ask this server");
            None
        }
    };

    let served = serve_until(listener, app, shutdown_signal(), config.shutdown_timeout).await;
    if let Some(commands) = commands {
        commands.abort();
    }
    runs.stop().await;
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
/// program is back; after an orderly end it would not.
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

/// Signing in, if the settings say so.
fn entrance(config: &Config, database: &Database) -> Result<Entrance, StartupError> {
    let settings =
        SignIn::from_env(|name| std::env::var(name).ok()).map_err(StartupError::SignIn)?;
    let Some(settings) = settings else {
        return Local::at(config.host.into())
            .map(Entrance::Local)
            .map_err(|e| {
                StartupError::SignIn(format!(
                    "IRONSTAR_HOST: {e}. Set IRONSTAR_SIGN_IN_SERVER and what belongs to it"
                ))
            });
    };
    let secret = std::fs::read_to_string(&settings.secret_file)
        .map_err(|e| StartupError::SignIn(format!("{}: {e}", settings.secret_file.display())))?;
    if settings.first.is_none() {
        tracing::warn!(
            "IRONSTAR_SIGN_IN_FIRST names nobody: only who has a right already comes in"
        );
    }
    let named = settings
        .first
        .map(|subject| Account::new(&settings.issuer, subject));
    let trusted = Trusted {
        issuer: settings.issuer,
        client: settings.client,
    };
    let server = SignInServer::new(trusted, secret.trim().to_owned())
        .map_err(|e| StartupError::SignIn(e.to_string()))?;
    Ok(Entrance::SignIn(Arc::new(Door {
        people: People::new(database, named),
        server,
        address: settings.address.origin().ascii_serialization(),
        name: Name::new("ironstar"),
        look: look(AssetManifest::load()),
        rights: &[],
    })))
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
        let n = tokio::time::timeout(Duration::from_millis(200), client.read(&mut got))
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
