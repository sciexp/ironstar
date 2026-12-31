//! The settings for signing in, the same for every program.

use std::path::PathBuf;

use ironstar_database::Database;
use ironstar_session::{Account, Trusted};
use url::Url;

use crate::key_pages::KeyRight;
use crate::pages::{Door, Look, Name};
use crate::people::People;
use crate::server::SignInServer;

/// What is needed for signing in: `…_ADDRESS`, `…_SIGN_IN_SERVER`, `…_SIGN_IN_CLIENT`,
/// `…_SIGN_IN_SECRET_FILE` and, for whoever always has every right, `…_SIGN_IN_ADMIN`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignIn {
    pub address: Url,
    pub issuer: String,
    pub client: String,
    pub secret_file: PathBuf,
    pub admin: Option<String>,
}

impl SignIn {
    /// Reads the settings of the program whose settings all begin like `IRONSTAR`. `get` finds a
    /// setting by its name.
    ///
    /// # Errors
    ///
    /// When only some of the settings are there, or the address is not one. A server that was
    /// meant to ask who comes must not start without asking.
    pub fn read(
        begins: &str,
        get: impl Fn(&str) -> Option<String>,
    ) -> Result<Option<Self>, String> {
        let get = |name: &String| get(name).filter(|value| !value.is_empty());
        let all = [
            "ADDRESS",
            "SIGN_IN_SERVER",
            "SIGN_IN_CLIENT",
            "SIGN_IN_SECRET_FILE",
        ]
        .map(|name| format!("{begins}_{name}"));
        let admin = get(&format!("{begins}_SIGN_IN_ADMIN"));
        let [address, issuer, client, secret_file] = all.each_ref().map(get);
        if let (None, None, None, None, None) = (&address, &issuer, &client, &secret_file, &admin) {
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
            .map_err(|e| format!("{begins}_ADDRESS: {e}"))?;
        if !safe(&address) || address.path() != "/" || address.query().is_some() {
            return Err(format!(
                "{begins}_ADDRESS must be an address like https://ironstar.example.org, without a path"
            ));
        }
        if !issuer.parse().is_ok_and(|url| safe(&url)) {
            return Err(format!(
                "{begins}_SIGN_IN_SERVER does not begin with https://"
            ));
        }
        Ok(Some(Self {
            address,
            issuer,
            client,
            secret_file: secret_file.into(),
            admin,
        }))
    }
    /// The door of the program with this name.
    ///
    /// # Errors
    ///
    /// When the file with the secret cannot be read, or no connection can be made.
    pub fn door(
        self,
        database: &Database,
        name: Name,
        look: Look,
        rights: &'static [KeyRight],
    ) -> Result<Door, String> {
        let secret = std::fs::read_to_string(&self.secret_file)
            .map_err(|e| format!("{}: {e}", self.secret_file.display()))?;
        if self.admin.is_none() {
            tracing::warn!(
                "No admin account is set: only people who already have a right can come in"
            );
        }
        let named = self
            .admin
            .map(|subject| Account::new(&self.issuer, subject));
        let trusted = Trusted {
            issuer: self.issuer,
            client: self.client,
        };
        let server =
            SignInServer::new(trusted, secret.trim().to_owned()).map_err(|e| e.to_string())?;
        Ok(Door {
            people: People::new(database, named),
            server,
            address: self.address.origin().ascii_serialization(),
            name,
            look,
            rights,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            SignIn::read("IRONSTAR", |name| {
                with.iter()
                    .chain(&all)
                    .find(|(known, _)| *known == name && name != without)
                    .map(|(_, value)| (*value).to_owned())
            })
        };
        assert_eq!(SignIn::read("IRONSTAR", |_| None), Ok(None));
        assert!(read("", &[]).unwrap().unwrap().admin.is_none());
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
}
