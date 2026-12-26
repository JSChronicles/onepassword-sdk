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
#![deny(missing_docs)]

use std::{fmt, time::Duration};

use reqwest::{
    Method, RequestBuilder, Response, StatusCode, Url,
    header::{AUTHORIZATION, HeaderValue},
};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Map, Value};

#[cfg(feature = "items")]
mod items;
#[cfg(feature = "items")]
mod references;
#[cfg(feature = "items")]
pub use items::{Field, Item, Items, Secret};
#[cfg(feature = "files")]
mod files;
#[cfg(feature = "files")]
pub use files::{File, Files};
#[cfg(feature = "server")]
mod server;
#[cfg(feature = "server")]
pub use server::Health;

/// Failures omit request URLs, tokens and response bodies.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// A required environment variable is missing or not valid UTF-8.
    Environment(&'static str),
    /// No resource matched the exact name, title or field identifier.
    NotFound,
    /// More than one resource matched. Use a unique ID instead.
    Ambiguous,
    /// The requested field exists but has no value.
    MissingValue,
    /// Expected a field reference with a vault, item, optional section and field.
    InvalidReference,
    /// The API returned a different resource or a title changed during lookup.
    LookupMismatch,
    /// The server URL is invalid or uses insecure remote HTTP.
    InvalidHost,
    /// The token is empty or contains invalid characters.
    InvalidToken,
    /// A resource ID is empty or contains unsupported characters.
    InvalidId,
    /// The HTTP client could not send the request or read the response.
    Transport,
    /// The server returned a non-success status.
    Http(StatusCode),
    /// The response does not match the expected schema.
    Decode,
    /// The request exceeded the time limit.
    Timeout,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Environment(key) => return write!(f, "missing or invalid {key}"),
            Self::NotFound => "no matching resource",
            Self::Ambiguous => "multiple matches, use a unique ID",
            Self::MissingValue => "field has no value",
            Self::InvalidReference => "invalid or unsupported Connect field reference",
            Self::LookupMismatch => "API response does not match the requested resource",
            Self::InvalidHost => "expected an HTTPS 1Password URL or loopback HTTP URL",
            Self::InvalidToken => "invalid 1Password token",
            Self::InvalidId => "invalid 1Password resource ID",
            Self::Transport => "1Password transport failure",
            Self::Http(status) => return write!(f, "1Password returned HTTP {status}"),
            Self::Decode => "unexpected 1Password response",
            Self::Timeout => "1Password request timed out",
        })
    }
}

impl std::error::Error for Error {}

impl Error {
    /// HTTP status, if the server returned a non-success response.
    pub fn status(&self) -> Option<StatusCode> {
        match self {
            Self::Http(status) => Some(*status),
            _ => None,
        }
    }
}

impl From<reqwest::Error> for Error {
    fn from(error: reqwest::Error) -> Self {
        if error.is_timeout() {
            Self::Timeout
        } else if error.is_decode() {
            Self::Decode
        } else {
            Self::Transport
        }
    }
}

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
    authorization: HeaderValue,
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
    client: Client,
    account: String,
}

#[cfg(any(feature = "events", feature = "users"))]
impl AdminClient {
    /// Supply a trusted regional API root, account ID and raw OAuth access token.
    pub fn new(host: &str, account: &str, token: &str) -> Result<Self, Error> {
        validate_id(account)?;
        Ok(Self {
            client: Client::new(host, token)?,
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
redacted_debug!(File, Files<'_>);
#[cfg(feature = "server")]
redacted_debug!(Health);

/// Reusable connection settings. Credentials are supplied at construction time.
#[derive(Clone, Debug)]
pub struct ClientConfig {
    /// Overall request timeout, including the response body. Defaults to 30 seconds.
    pub timeout: Duration,
}

impl Default for ClientConfig {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(30),
        }
    }
}

impl ClientConfig {
    /// Read OP_CONNECT_HOST and OP_CONNECT_TOKEN once and build a client.
    pub fn from_env(&self) -> Result<Client, Error> {
        let read = |key: &'static str| std::env::var(key).map_err(|_| Error::Environment(key));
        self.bearer(&read("OP_CONNECT_HOST")?, &read("OP_CONNECT_TOKEN")?)
    }

    /// Connect to a trusted server root using a raw Connect token.
    pub fn bearer(&self, host: &str, token: &str) -> Result<Client, Error> {
        let base = server_root(host)?;
        if token.is_empty() || !token.bytes().all(|byte| byte.is_ascii_graphic()) {
            return Err(Error::InvalidToken);
        }
        let mut authorization =
            HeaderValue::from_str(&format!("Bearer {token}")).map_err(|_| Error::InvalidToken)?;
        authorization.set_sensitive(true);
        let http = self.http()?;
        Ok(Client {
            http,
            base,
            authorization,
        })
    }
}

fn server_root(host: &str) -> Result<Url, Error> {
    let base = Url::parse(host).map_err(|_| Error::InvalidHost)?;
    let local = matches!(base.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    if !(base.scheme() == "https" || (local && base.scheme() == "http"))
        || !base.username().is_empty()
        || base.password().is_some()
        || base.query().is_some()
        || base.fragment().is_some()
    {
        return Err(Error::InvalidHost);
    }
    Ok(base)
}

impl ClientConfig {
    fn http(&self) -> Result<reqwest::Client, Error> {
        let http = reqwest::Client::builder()
            .user_agent(concat!("onepassword-sdk/", env!("CARGO_PKG_VERSION")))
            .timeout(self.timeout)
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        Ok(http)
    }
}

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
        Ok(self
            .http
            .request(method, url)
            .header(AUTHORIZATION, self.authorization.clone()))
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

async fn send(request: RequestBuilder) -> Result<Response, Error> {
    let response = request.send().await?;
    if response.status().is_success() {
        Ok(response)
    } else {
        Err(Error::Http(response.status()))
    }
}

async fn json<T: DeserializeOwned>(request: RequestBuilder) -> Result<T, Error> {
    Ok(send(request).await?.json().await?)
}
