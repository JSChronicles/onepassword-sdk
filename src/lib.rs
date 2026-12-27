//! Async access to 1Password Connect, Users, Events and Partnership APIs.
//!
//! Use [Client] for Connect. The optional `users` and `events` features expose
//! `AdminClient` and `oauth::OAuthClient`. The `partnership` feature exposes
//! `partnership::PartnershipClient` for billing operations.
//!
//! ```no_run
//! # async fn example() -> Result<(), Box<dyn std::error::Error>> {
//! use onepassword_sdk::Client;
//! let client = Client::from_env()?;
//! let vault = client.vaults().by_name("Engineering").await?;
//! # #[cfg(feature = "items")]
//! let login = client.items(&vault.id).by_title("Database").await?;
//! # Ok(()) }
//! ```
//!
//! Requests return [Error] on invalid input, transport failures, non-success
//! status codes and malformed responses. Treat returned data as confidential.
#![cfg_attr(feature = "full", doc = include_str!("guide.md"))]
#![deny(missing_docs)]

use std::fmt;

use reqwest::{Method, Url};
use serde::Deserialize;
use serde_json::{Map, Value};

#[cfg(feature = "items")]
mod items;

#[cfg(feature = "items")]
pub use models::{Category, CharacterSet, FieldKind, ItemFilter, NewItem, PasswordRecipe};
#[cfg(feature = "items")]
mod references;
#[cfg(feature = "items")]
pub use items::{Field, Item, Items, Secret};
#[cfg(feature = "files")]
mod files;
#[cfg(feature = "files")]
pub use files::{Download, File, Files};
#[cfg(feature = "server")]
mod server;
#[cfg(feature = "server")]
pub use server::Health;

mod error;
#[cfg(feature = "observability")]
pub mod observability;
mod transport;
pub use error::{ApiCode, Diagnostics, Error};
pub use transport::ClientConfig;
use transport::RequestBuilder;
use transport::json;
#[cfg(any(
    feature = "oauth",
    feature = "partnership",
    feature = "files",
    feature = "items",
    feature = "server"
))]
use transport::send;
#[cfg(feature = "oauth")]
use transport::server_root;

/// Vault metadata.
#[derive(Deserialize)]
pub struct Vault {
    /// Vault identifier.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Additional server properties such as contentVersion.
    #[serde(flatten)]
    pub metadata: Map<String, Value>,
}

/// Reusable Connect client. Clones share a connection pool.
#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    base: Url,
    token: std::sync::Arc<zeroize::Zeroizing<String>>,
    retries: u8,
}

macro_rules! redacted_debug {
    ($($name:ty),+) => {$(
        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_struct(stringify!($name)).finish_non_exhaustive()
            }
        }
    )+};
}
redacted_debug!(Client, Vault);
mod builder;
#[cfg(feature = "embedded")]
pub mod embedded;
#[cfg(feature = "service-account")]
mod service_account;
#[cfg(feature = "service-account")]
pub use service_account::ServiceAccount;
#[cfg(feature = "items")]
mod secrets;
#[cfg(feature = "items")]
pub use secrets::{SecretConfig, Secrets, ValidationErrors};
#[cfg(feature = "items")]
mod models;
pub use builder::{Builder, OnePassword};
#[cfg(feature = "events")]
pub mod events;
#[cfg(feature = "oauth")]
pub mod oauth;
#[cfg(feature = "partnership")]
pub mod partnership;
#[cfg(feature = "users")]
pub mod users;
#[cfg(any(feature = "events", feature = "users"))]
/// Regional Users and Events API client bound to an account and OAuth access token.
#[derive(Clone)]
pub struct AdminClient {
    auth: auth::Auth,
    account: String,
}

#[cfg(any(feature = "events", feature = "users"))]
mod auth;
#[cfg(any(feature = "users", feature = "events"))]
impl AdminClient {
    async fn client(&self) -> Result<Client, Error> {
        self.auth.client().await
    }
    /// Renew access tokens on demand using the regional OAuth application.
    pub fn managed(host: &str, account: &str, id: &str, secret: &str) -> Result<Self, Error> {
        validate_id(account)?;
        Ok(Self {
            auth: auth::Auth::managed(host, id, secret, ClientConfig::default())?,
            account: account.into(),
        })
    }
    /// Supply a trusted regional API root, account ID and raw OAuth access token.
    pub fn new(host: &str, account: &str, token: &str) -> Result<Self, Error> {
        validate_id(account)?;
        Ok(Self {
            auth: auth::Auth::Fixed(Client::new(host, token)?),
            account: account.into(),
        })
    }
}

#[cfg(any(feature = "events", feature = "users"))]
/// One page of results. The token is opaque and may contain sensitive metadata.
#[derive(Deserialize)]
pub struct Page<T> {
    /// Records in this page.
    pub results: Vec<T>,
    /// Continuation token, if supplied.
    pub next_page_token: Option<String>,
}
#[cfg(any(feature = "events", feature = "users"))]
impl<T> fmt::Debug for Page<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Page").finish_non_exhaustive()
    }
}
#[cfg(any(feature = "events", feature = "users"))]
redacted_debug!(AdminClient);
#[cfg(feature = "items")]
redacted_debug!(Item, Field, Secret, Items<'_>);
#[cfg(feature = "files")]
redacted_debug!(Download, File, Files<'_>);
#[cfg(feature = "server")]
redacted_debug!(Health);

fn validate_id(id: &str) -> Result<(), Error> {
    if id.is_empty()
        || !id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err(Error::InvalidId);
    }
    Ok(())
}

/// Operations on accessible vaults.
#[derive(Debug, Clone, Copy)]
pub struct Vaults<'a>(&'a Client);

impl Vaults<'_> {
    /// List every accessible vault.
    pub async fn list(&self) -> Result<Vec<Vault>, Error> {
        self.0.list_vaults(None).await
    }

    /// Fetch a vault by ID.
    pub async fn get(&self, id: &str) -> Result<Vault, Error> {
        self.0.get_vault(id).await
    }

    /// Find exactly one vault by its case-sensitive display name.
    pub async fn by_name(&self, name: &str) -> Result<Vault, Error> {
        let vaults = self.0.list_vaults(Some(name)).await?;
        unique(vaults.into_iter().filter(|vault| vault.name == name))
    }
}

fn unique<T>(mut matches: impl Iterator<Item = T>) -> Result<T, Error> {
    let first = matches.next().ok_or(Error::NotFound)?;
    if matches.next().is_some() {
        Err(Error::Ambiguous)
    } else {
        Ok(first)
    }
}

impl Client {
    /// Supply the trusted server root (before /v1) and raw Connect access token.
    /// Accepts HTTPS and loopback HTTP. Redirects are disabled.
    pub fn new(host: &str, token: &str) -> Result<Self, Error> {
        ClientConfig::default().bearer(host, token)
    }

    /// Read OP_CONNECT_HOST and OP_CONNECT_TOKEN with default settings.
    pub fn from_env() -> Result<Self, Error> {
        ClientConfig::default().from_env()
    }

    /// Access vault operations through this client's connection pool.
    pub fn vaults(&self) -> Vaults<'_> {
        Vaults(self)
    }

    fn request(&self, method: Method, path: &[&str]) -> Result<RequestBuilder, Error> {
        for id in path {
            validate_id(id)?;
        }
        self.endpoint(method, &["v1"], path)
    }

    fn endpoint(
        &self,
        method: Method,
        prefix: &[&str],
        path: &[&str],
    ) -> Result<RequestBuilder, Error> {
        let mut url = self.base.clone();
        url.path_segments_mut()
            .map_err(|_| Error::InvalidHost)?
            .pop_if_empty()
            .extend(prefix)
            .extend(path);
        Ok(RequestBuilder(
            self.http
                .request(method, url)
                .bearer_auth(self.token.as_str()),
            self.retries,
        ))
    }

    /// List accessible vaults, optionally matching a name exactly.
    pub async fn list_vaults(&self, name: Option<&str>) -> Result<Vec<Vault>, Error> {
        let request = self.request(Method::GET, &["vaults"])?;
        json(filtered(request, "name", name)).await
    }

    /// Fetch one vault by ID.
    pub async fn get_vault(&self, vault: &str) -> Result<Vault, Error> {
        let result: Vault = json(self.request(Method::GET, &["vaults", vault])?).await?;
        if result.id != vault {
            return Err(Error::LookupMismatch);
        }
        Ok(result)
    }
}

fn filtered(request: RequestBuilder, key: &str, term: Option<&str>) -> RequestBuilder {
    match term {
        Some(term) => request.query(&[("filter", format!("{key} eq {}", Value::from(term)))]),
        None => request,
    }
}
#[cfg(any(feature = "users", feature = "events"))]
mod pagination;
