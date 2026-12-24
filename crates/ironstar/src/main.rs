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
//! 3. Initialize Prometheus metrics recorder
//! 4. Create parent directories and SQLite pool
//! 5. Run database migrations
//! 6. Load asset manifest (graceful fallback)
//! 7. Initialize Zenoh event bus (optional, graceful fallback)
//! 8. Initialize DuckDB analytics pool (optional, graceful fallback)
//! 9. Attach DuckLake catalogs (embedded first, network fallback)
//! 10. Initialize analytics cache layer
//! 11. Spawn cache invalidation subscriber
//! 12. Construct AppState
//! 13. Compose router
//! 14. Start server with graceful shutdown

use axum::extract::FromRef;
use ironstar::config::Config;
use ironstar::infrastructure::{
    AnalyticsCache, AssetManifest, CachedAnalyticsService, DuckDBService, ZenohEventBus,
    embedded_catalogs, init_prometheus_recorder, open_embedded_session, spawn_cache_invalidation,
};
use ironstar::presentation::analytics::AnalyticsAppState;
use ironstar::presentation::app_router;
use ironstar::presentation::middleware::changes_from_own_pages;
use ironstar::state::AppState;
use sqlx::sqlite::SqlitePoolOptions;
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

    #[error("Failed to connect to database: {0}")]
    Database(#[from] sqlx::Error),

    #[error("Failed to run migrations: {0}")]
    Migration(#[from] sqlx::migrate::MigrateError),

    #[error("Failed to bind to address: {0}")]
    Bind(std::io::Error),

    #[error("Failed to install metrics recorder: {0}")]
    MetricsRecorder(#[from] metrics_exporter_prometheus::BuildError),
}

/// Where the catalogues that come with ironstar lie, and all the data they name.
const CATALOG_ADDRESS: &str = "hf://datasets/sciexp/fixtures/";

#[tokio::main]
async fn main() -> Result<(), StartupError> {
    // 1. Load configuration
    let config = Config::from_env();

    // 2. Initialize tracing
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "ironstar=debug,tower_http=debug".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    tracing::info!(
        port = config.port,
        database_url = %config.database_url,
        enable_zenoh = config.enable_zenoh,
        enable_analytics = config.enable_analytics,
        shutdown_timeout_secs = config.shutdown_timeout.as_secs(),
        "Starting ironstar"
    );

    // 3. Initialize Prometheus metrics recorder
    let prometheus_handle = init_prometheus_recorder()?;
    tracing::info!("Prometheus metrics recorder initialized");

    // 4. Create parent directories if needed
    if let Some(dir) = config.database_dir()
        && !dir.exists()
    {
        tracing::info!(path = %dir.display(), "Creating database directory");
        std::fs::create_dir_all(&dir)?;
    }

    // 5. Create SQLite pool
    tracing::debug!(url = %config.database_url, "Connecting to database");
    let db_pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect(&config.database_url)
        .await?;

    // 6. Run migrations
    tracing::info!("Running database migrations");
    sqlx::migrate!("./migrations").run(&db_pool).await?;
    tracing::info!("Database migrations complete");

    // 7. Load asset manifest (graceful fallback)
    let assets = AssetManifest::load();
    if assets.is_empty() {
        tracing::warn!(
            "Asset manifest empty - frontend build may not have run. \
             Static assets will use fallback paths."
        );
    } else {
        tracing::debug!("Asset manifest loaded");
    }

    // 8. Initialize Zenoh event bus (optional)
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

    // 9. Initialize DuckDB analytics pool (optional)
    let analytics = if config.enable_analytics {
        let mut builder = async_duckdb::PoolBuilder::new().num_conns(config.analytics_num_conns);
        if let Some(ref path) = config.analytics_database_path {
            builder = builder.path(path);
        }
        match builder.open().await {
            Ok(pool) => {
                tracing::info!(
                    num_conns = config.analytics_num_conns,
                    path = ?config.analytics_database_path,
                    "DuckDB analytics pool initialized"
                );

                // Load httpfs and ducklake extensions on all connections
                let service = DuckDBService::new(Some(pool.clone()));
                match service.initialize_extensions().await {
                    Ok(()) => {
                        tracing::info!("DuckDB extensions loaded (httpfs, ducklake)");

                        // Attach embedded DuckLake catalogs (zero-latency, from binary)
                        match embedded_catalogs::attach_all(&service).await {
                            Ok(names) if !names.is_empty() => {
                                tracing::info!(
                                    catalogs = ?names,
                                    source = "embedded",
                                    "Attached embedded DuckLake catalogs"
                                );
                            }
                            Ok(_) => {
                                // No embedded catalogs — fall back to network ATTACH
                                tracing::debug!("No embedded catalogs, trying network ATTACH");
                                let catalog_uri =
                                    format!("ducklake:{CATALOG_ADDRESS}lakes/frozen/space.db");
                                match service.attach_catalog("space", &catalog_uri).await {
                                    Ok(()) => {
                                        tracing::info!(
                                            catalog = "space",
                                            source = "hf://sciexp/fixtures",
                                            "Attached DuckLake catalog via network"
                                        );
                                    }
                                    Err(e) => {
                                        tracing::warn!(
                                            error = %e,
                                            catalog = "space",
                                            "Failed to attach DuckLake catalog, \
                                             continuing without demo data"
                                        );
                                    }
                                }
                            }
                            Err(e) => {
                                tracing::warn!(
                                    error = %e,
                                    "Failed to attach embedded catalogs"
                                );
                            }
                        }

                        // Whoever may ask a query must not read or write the rest of
                        // this machine with it.
                        let mut readable = vec![CATALOG_ADDRESS.to_string()];
                        match config.data_dir_names() {
                            Ok(names) => readable.extend(names),
                            Err(e) => tracing::warn!(
                                error = %e,
                                dir = ?config.data_dir,
                                "IRONSTAR_DATA_DIR cannot be read, queries will not see it"
                            ),
                        }
                        match service.confine(readable).await {
                            Ok(()) => Some(pool),
                            Err(e) => {
                                tracing::warn!(
                                    error = %e,
                                    "DuckDB could not be confined, continuing without analytics"
                                );
                                None
                            }
                        }
                    }
                    Err(e) => {
                        tracing::warn!(
                            error = %e,
                            "Failed to load DuckDB extensions, continuing without analytics"
                        );
                        None
                    }
                }
            }
            Err(e) => {
                tracing::warn!(
                    error = %e,
                    "Failed to initialize DuckDB analytics pool, continuing without analytics"
                );
                None
            }
        }
    } else {
        tracing::info!("DuckDB analytics disabled by configuration");
        None
    };

    // 10. Initialize analytics cache layer (if analytics available)
    let cached_analytics = analytics.as_ref().map(|pool| {
        let service = DuckDBService::new(Some(pool.clone()));
        let cache = AnalyticsCache::new();
        let cached = CachedAnalyticsService::new(service, cache);
        tracing::info!("Analytics cache layer initialized");
        cached
    });

    // 11. Spawn cache invalidation subscriber (if both Zenoh and cached analytics)
    if let (Some(bus), Some(cached)) = (&event_bus, &cached_analytics) {
        let registry = ironstar::infrastructure::CacheInvalidationRegistry::new(cached.clone());
        // Dependencies will be registered as domain aggregates are added.
        // For now, the registry is empty and ready for 3gd domain integration.
        let _handle = spawn_cache_invalidation(bus.session().clone(), registry);
        tracing::info!("Cache invalidation subscriber spawned");
    }

    // 12. Construct AppState
    let mut app_state = AppState::new(db_pool.clone(), assets, prometheus_handle);
    if let Some(bus) = event_bus {
        app_state = app_state.with_event_bus(bus);
    }
    let analytics_to_close = analytics.clone();
    if let Some(pool) = analytics {
        app_state = app_state.with_analytics(pool);
    }
    if let Some(cached) = cached_analytics {
        app_state = app_state.with_cached_analytics(cached);
    }

    // 13. Compose router
    let query_sessions = AnalyticsAppState::from_ref(&app_state).query_session_repo;
    let app = app_router(app_state).layer(axum::middleware::from_fn_with_state(
        config.socket_addr().ip().is_loopback(),
        changes_from_own_pages,
    ));

    // 14. Start server with graceful shutdown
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

    serve_until(listener, app, shutdown_signal(), config.shutdown_timeout)
        .await
        .map_err(StartupError::Bind)?;

    // DuckDB clears up on threads of its own, and crashes if the process ends meanwhile.
    if let Some(pool) = analytics_to_close {
        match tokio::time::timeout(config.shutdown_timeout, pool.close()).await {
            Ok(Ok(())) => {}
            Ok(Err(error)) => tracing::warn!(%error, "DuckDB was not closed"),
            Err(_) => tracing::warn!("DuckDB still works on a query, stopping without closing it"),
        }
    }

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
    let server = axum::serve(listener, app).with_graceful_shutdown(async move {
        stop.await;
        tracing::info!(limit_secs = limit.as_secs(), "Waiting for open requests");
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
            axum::body::Body::from_stream(futures::stream::pending::<
                Result<axum::body::Bytes, std::convert::Infallible>,
            >())
        });
        let (ended, _) = stop_during(page, Duration::from_millis(300)).await;
        assert!(ended);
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
