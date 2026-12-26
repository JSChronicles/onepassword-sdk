use crate::{Client, Error};
use reqwest::{RequestBuilder, Response, Url, header::HeaderValue};
use serde::de::DeserializeOwned;
use std::time::Duration;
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

pub(crate) fn server_root(host: &str) -> Result<Url, Error> {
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
    pub(crate) fn http(&self) -> Result<reqwest::Client, Error> {
        let http = reqwest::Client::builder()
            .user_agent(concat!("onepassword-sdk/", env!("CARGO_PKG_VERSION")))
            .timeout(self.timeout)
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        Ok(http)
    }
}

pub(crate) async fn send(request: RequestBuilder) -> Result<Response, Error> {
    let response = request.send().await?;
    if response.status().is_success() {
        Ok(response)
    } else {
        Err(Error::Http(response.status()))
    }
}

pub(crate) async fn json<T: DeserializeOwned>(request: RequestBuilder) -> Result<T, Error> {
    Ok(send(request).await?.json().await?)
}
