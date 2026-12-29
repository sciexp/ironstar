//! Application configuration loaded from environment variables.
//!
//! Configuration follows the twelve-factor app methodology: all configuration
//! is loaded from environment variables with sensible defaults for development.
//!
//! # Environment variables
//!
//! All ironstar-specific variables use the `IRONSTAR_` prefix:
//!
//! | Variable | Default | Description |
//! |----------|---------|-------------|
//! | `IRONSTAR_HOST` | 127.0.0.1 | IPv4 address to listen on; `0.0.0.0` lets other machines in, and needs the settings for signing in |
//! | `IRONSTAR_PORT` | 3000 | HTTP server port |
//! | `IRONSTAR_DATABASE` | `./data/ironstar.db` | File with the log and the sign-ins |
//! | `IRONSTAR_ENABLE_ZENOH` | true | Enable Zenoh event bus |
//! | `IRONSTAR_DATA_DIR` | (none) | Folder with the tables; without it there are no queries and no charts, and runs fail. With `--local` it is `tables` beside the database |
//! | `IRONSTAR_BUNDLED_DATASETS` | false | With sign-in, bring in the datasets that come with ironstar. With `--local` this is always done |
//! | `IRONSTAR_WORKER` | (none) | The program that computes, with its full path; without it only rows can be counted |
//! | `IRONSTAR_SHUTDOWN_TIMEOUT_SECS` | 30 | Graceful shutdown timeout |
//! | `IRONSTAR_NOTICE` | (none) | A sentence on top of every page, such as that this is a trial copy |
//!
//! Signing in. All of these are needed, or none; then nobody signs in, and ironstar listens on
//! its own machine only.
//!
//! | Variable | Description |
//! |----------|-------------|
//! | `IRONSTAR_ADDRESS` | Where browsers find ironstar, like `https://ironstar.example.org` |
//! | `IRONSTAR_SIGN_IN_SERVER` | The issuer of the OpenID Connect server, exactly as it calls itself |
//! | `IRONSTAR_SIGN_IN_CLIENT` | ironstar's name at that server |
//! | `IRONSTAR_SIGN_IN_SECRET_FILE` | File with the secret that belongs to that name |
//! | `IRONSTAR_SIGN_IN_ADMIN` | Subject of the account that may always do everything. Only this one can be left out |
//!
//! Standard variables (no prefix):
//!
//! | Variable | Default | Description |
//! |----------|---------|-------------|
//! | `RUST_LOG` | `ironstar=debug,tower_http=debug` | Tracing filter |

use std::env;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::time::Duration;

/// Application configuration loaded from environment variables.
///
/// Use [`Config::from_env()`] to load configuration at startup.
#[derive(Debug, Clone)]
pub struct Config {
    /// Address to listen on. Other than this machine only when people sign in.
    pub host: Ipv4Addr,

    /// HTTP server port.
    pub port: u16,

    /// The file with the log and the sign-ins.
    pub database: PathBuf,

    /// Whether to enable the Zenoh event bus.
    ///
    /// When disabled, commands still work, but no open page learns of changes: the feeds answer
    /// with 503, and the page says all the time that the server does not answer.
    pub enable_zenoh: bool,

    /// Folder with the tables and the list of them. Queries read the tables and nothing
    /// else on this machine. Without it, queries are answered with 503.
    pub data_dir: Option<PathBuf>,

    /// Whether to bring in the datasets that come with the program also when people sign in.
    pub bundled_datasets: bool,

    /// The program that computes. It gets a table on its standard input and writes one to its
    /// standard output, both as an Arrow stream.
    pub worker: Option<PathBuf>,

    /// A sentence on top of every page.
    pub notice: Option<String>,

    /// Graceful shutdown timeout.
    ///
    /// When shutdown is signaled, the server waits this long for in-flight
    /// requests to complete before forcefully terminating.
    pub shutdown_timeout: Duration,
}

impl Config {
    /// Load configuration from environment variables.
    ///
    /// Missing variables use sensible defaults for local development.
    /// Invalid values are logged as warnings and fall back to defaults.
    #[must_use]
    pub fn from_env() -> Self {
        let host = host_from(env::var("IRONSTAR_HOST").ok().as_deref());

        let port = env::var("IRONSTAR_PORT")
            .ok()
            .and_then(|s| {
                s.parse().ok().or_else(|| {
                    tracing::warn!(
                        value = %s,
                        "Invalid IRONSTAR_PORT value, using default"
                    );
                    None
                })
            })
            .unwrap_or(3000);

        let database = env::var_os("IRONSTAR_DATABASE")
            .map_or_else(|| PathBuf::from("./data/ironstar.db"), PathBuf::from);

        let enable_zenoh = env::var("IRONSTAR_ENABLE_ZENOH")
            .map(|s| !matches!(s.to_lowercase().as_str(), "false" | "0" | "no"))
            .unwrap_or(true);

        let data_dir = env::var_os("IRONSTAR_DATA_DIR").map(PathBuf::from);
        let bundled_datasets = bundled_from(env::var("IRONSTAR_BUNDLED_DATASETS").ok().as_deref());
        let worker = env::var_os("IRONSTAR_WORKER").map(PathBuf::from);
        // The worker gets an empty environment, without `PATH`, so its full path is needed.
        let worker = worker.filter(|program| {
            let there = program.is_absolute() && program.is_file();
            if !there {
                tracing::warn!(program = %program.display(), "IRONSTAR_WORKER is not the full path of a program, continuing without a worker");
            }
            there
        });

        let notice = env::var("IRONSTAR_NOTICE").ok();
        let notice = notice.filter(|text| !text.trim().is_empty());

        let shutdown_timeout_secs: u64 = env::var("IRONSTAR_SHUTDOWN_TIMEOUT_SECS")
            .ok()
            .and_then(|s| {
                s.parse().ok().or_else(|| {
                    tracing::warn!(
                        value = %s,
                        "Invalid IRONSTAR_SHUTDOWN_TIMEOUT_SECS value, using default"
                    );
                    None
                })
            })
            .unwrap_or(30);

        Self {
            host,
            port,
            database,
            enable_zenoh,
            data_dir,
            bundled_datasets,
            worker,
            notice,
            shutdown_timeout: Duration::from_secs(shutdown_timeout_secs),
        }
    }

    /// Get the socket address to bind the HTTP server to.
    #[must_use]
    pub fn socket_addr(&self) -> SocketAddr {
        SocketAddr::from((self.host, self.port))
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            host: Ipv4Addr::LOCALHOST,
            port: 3000,
            database: PathBuf::from("./data/ironstar.db"),
            enable_zenoh: true,
            data_dir: None,
            bundled_datasets: false,
            worker: None,
            notice: None,
            shutdown_timeout: Duration::from_secs(30),
        }
    }
}

/// Only this machine, unless another address is named.
fn host_from(value: Option<&str>) -> Ipv4Addr {
    let Some(value) = value else {
        return Ipv4Addr::LOCALHOST;
    };
    value.parse().unwrap_or_else(|_| {
        tracing::warn!(value = %value, "Invalid IRONSTAR_HOST value, using default");
        Ipv4Addr::LOCALHOST
    })
}

/// Only when it is asked for.
fn bundled_from(value: Option<&str>) -> bool {
    let Some(value) = value else {
        return false;
    };
    match value.to_lowercase().as_str() {
        "true" | "1" | "yes" => true,
        "false" | "0" | "no" => false,
        _ => {
            tracing::warn!(value = %value, "Invalid IRONSTAR_BUNDLED_DATASETS value, using default");
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_values() {
        let config = Config::default();
        assert_eq!(config.port, 3000);
        assert_eq!(config.database, PathBuf::from("./data/ironstar.db"));
        assert!(config.enable_zenoh);
        assert_eq!(config.shutdown_timeout, Duration::from_secs(30));
    }

    #[test]
    fn socket_addr_binding() {
        let config = Config {
            port: 8080,
            ..Default::default()
        };
        assert_eq!(config.socket_addr().to_string(), "127.0.0.1:8080");
    }

    #[test]
    fn datasets_come_in_beside_sign_in_only_when_asked_for() {
        for yes in ["true", "1", "yes", "Yes"] {
            assert!(bundled_from(Some(yes)), "{yes}");
        }
        for no in [None, Some("false"), Some("0"), Some("no"), Some("maybe")] {
            assert!(!bundled_from(no), "{no:?}");
        }
    }

    #[test]
    fn only_a_setting_opens_it_to_others() {
        assert_eq!(host_from(None), Ipv4Addr::LOCALHOST);
        assert_eq!(host_from(Some("0.0.0.0")), Ipv4Addr::UNSPECIFIED);
        assert_eq!(host_from(Some("everybody")), Ipv4Addr::LOCALHOST);
    }
}
