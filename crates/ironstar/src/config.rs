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
//! | `IRONSTAR_HOST` | 127.0.0.1 | IPv4 address to listen on; `0.0.0.0` lets other machines in |
//! | `IRONSTAR_PORT` | 3000 | HTTP server port |
//! | `IRONSTAR_DATABASE` | `./data/ironstar.db` | File with the log and the sign-ins |
//! | `IRONSTAR_ENABLE_ZENOH` | true | Enable Zenoh event bus |
//! | `IRONSTAR_DATA_DIR` | (none) | Folder with the tables; without it there are no queries and no charts |
//! | `IRONSTAR_FIT` | (none) | The program that fits a model, with its full path; without it no fit can be asked for |
//! | `IRONSTAR_SHUTDOWN_TIMEOUT_SECS` | 30 | Graceful shutdown timeout |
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
//! | `IRONSTAR_SIGN_IN_FIRST` | Subject of the account that may always do everything. Only this one can be left out |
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

use url::Url;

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
    /// When disabled, event publishing is skipped but commands still work.
    /// Useful for testing or resource-constrained environments.
    pub enable_zenoh: bool,

    /// Folder with the tables, each a folder `name.lance`. Queries read them and nothing
    /// else on this machine. Without it, queries are answered with 503.
    pub data_dir: Option<PathBuf>,

    /// The program that fits the predator-prey model, `ironstar-fit` of this flake.
    pub fit: Option<PathBuf>,

    /// Graceful shutdown timeout.
    ///
    /// When shutdown is signaled, the server waits this long for in-flight
    /// requests to complete before forcefully terminating.
    pub shutdown_timeout: Duration,
}

/// What is needed for signing in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignIn {
    pub address: Url,
    pub issuer: String,
    pub client: String,
    pub secret_file: PathBuf,
    pub first: Option<String>,
}

impl SignIn {
    /// # Errors
    ///
    /// When only some of the settings are there, or the address is not one. A server that was
    /// meant to ask who comes must not start without asking.
    pub fn from_env(get: impl Fn(&str) -> Option<String>) -> Result<Option<Self>, String> {
        let get = |name| get(name).filter(|value| !value.is_empty());
        let all = [
            "IRONSTAR_ADDRESS",
            "IRONSTAR_SIGN_IN_SERVER",
            "IRONSTAR_SIGN_IN_CLIENT",
            "IRONSTAR_SIGN_IN_SECRET_FILE",
        ];
        let first = get("IRONSTAR_SIGN_IN_FIRST");
        let [address, issuer, client, secret_file] = all.map(get);
        if let (None, None, None, None, None) = (&address, &issuer, &client, &secret_file, &first) {
            return Ok(None);
        }
        let (Some(address), Some(issuer), Some(client), Some(secret_file)) =
            (address, issuer, client, secret_file)
        else {
            return Err(format!("signing in needs all of {}", all.join(", ")));
        };
        let safe = |url: &Url| {
            url.scheme() == "https"
                || url.scheme() == "http"
                    && matches!(url.host_str(), Some("localhost" | "127.0.0.1"))
        };
        let address: Url = address
            .parse()
            .map_err(|e| format!("IRONSTAR_ADDRESS: {e}"))?;
        if !safe(&address) || address.path() != "/" || address.query().is_some() {
            return Err("IRONSTAR_ADDRESS is not like https://ironstar.example.org".into());
        }
        if !issuer.parse().is_ok_and(|url| safe(&url)) {
            return Err("IRONSTAR_SIGN_IN_SERVER does not begin with https://".into());
        }
        Ok(Some(Self {
            address,
            issuer,
            client,
            secret_file: secret_file.into(),
            first,
        }))
    }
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
        let fit = env::var_os("IRONSTAR_FIT").map(PathBuf::from);
        // It is started without any settings, `PATH` included.
        let fit = fit.filter(|program| {
            let there = program.is_absolute() && program.is_file();
            if !there {
                tracing::warn!(program = %program.display(), "IRONSTAR_FIT is not the full path of a program, continuing without fits");
            }
            there
        });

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
            fit,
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
            fit: None,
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
    fn signing_in_is_set_as_a_whole_or_not_at_all() {
        let all = [
            ("IRONSTAR_ADDRESS", "https://ironstar.example.org"),
            (
                "IRONSTAR_SIGN_IN_SERVER",
                "https://auth.example.org/auth/v1/",
            ),
            ("IRONSTAR_SIGN_IN_CLIENT", "ironstar"),
            ("IRONSTAR_SIGN_IN_SECRET_FILE", "/run/secret"),
        ];
        let read = |without: &str, with: &[(&str, &str)]| {
            SignIn::from_env(|name| {
                with.iter()
                    .chain(&all)
                    .find(|(known, _)| *known == name && name != without)
                    .map(|(_, value)| (*value).to_owned())
            })
        };
        assert_eq!(SignIn::from_env(|_| None), Ok(None));
        assert!(read("", &[]).unwrap().unwrap().first.is_none());
        for (missing, _) in all {
            assert!(read(missing, &[]).is_err(), "{missing}");
        }
        for address in [
            "ironstar.example.org",
            "http://ironstar.example.org",
            "https://a.org/x",
        ] {
            assert!(
                read("", &[("IRONSTAR_ADDRESS", address)]).is_err(),
                "{address}"
            );
        }
        assert!(read("", &[("IRONSTAR_ADDRESS", "http://localhost:3000")]).is_ok());
        assert!(
            read(
                "",
                &[("IRONSTAR_SIGN_IN_SERVER", "http://auth.example.org")]
            )
            .is_err()
        );
    }

    #[test]
    fn only_a_setting_opens_it_to_others() {
        assert_eq!(host_from(None), Ipv4Addr::LOCALHOST);
        assert_eq!(host_from(Some("0.0.0.0")), Ipv4Addr::UNSPECIFIED);
        assert_eq!(host_from(Some("everybody")), Ipv4Addr::LOCALHOST);
    }
}
