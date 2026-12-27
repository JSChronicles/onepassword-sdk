//! OAuth client credentials for the Users and Events APIs.
use super::{ClientConfig, Error, json, send, server_root};
use reqwest::{RequestBuilder, Url};
use serde::Deserialize;
use std::fmt;

/// OAuth application credentials bound to one trusted regional API server.
#[derive(Clone)]
pub struct OAuthClient {
    http: reqwest::Client,
    base: Url,
    id: String,
    secret: zeroize::Zeroizing<String>,
}

/// Short-lived credentials. Do not log the access token.
#[derive(Deserialize)]
pub struct AccessToken {
    /// Raw bearer token.
    pub access_token: String,
    /// Token type returned by the server.
    pub token_type: String,
    /// Lifetime in seconds.
    pub expires_in: u64,
    /// Granted scopes.
    pub scope: Option<String>,
}

/// Introspection response. Inactive tokens may have no metadata.
#[derive(Deserialize)]
pub struct TokenInfo {
    /// Whether the token is currently active.
    pub active: bool,
    /// Scope, client, expiration and other server properties.
    #[serde(flatten)]
    pub metadata: serde_json::Map<String, serde_json::Value>,
}
redacted_debug!(OAuthClient, AccessToken, TokenInfo);

impl OAuthClient {
    /// Supply the regional API root and the OAuth application's ID and secret.
    pub fn new(host: &str, id: &str, secret: &str) -> Result<Self, Error> {
        Self::configured(host, id, secret, &ClientConfig::default())
    }
    pub(crate) fn configured(
        host: &str,
        id: &str,
        secret: &str,
        config: &ClientConfig,
    ) -> Result<Self, Error> {
        let base = server_root(host)?;
        super::validate_id(id)?;
        if secret.is_empty() {
            return Err(Error::InvalidToken);
        }
        Ok(Self {
            http: config.http()?,
            base,
            id: id.into(),
            secret: zeroize::Zeroizing::new(secret.to_owned()),
        })
    }

    fn post(&self, operation: &str) -> Result<RequestBuilder, Error> {
        let mut url = self.base.clone();
        url.path_segments_mut()
            .map_err(|_| Error::InvalidHost)?
            .pop_if_empty()
            .extend(["v1", "oauth", operation]);
        Ok(self
            .http
            .post(url)
            .basic_auth(&self.id, Some(self.secret.as_str())))
    }

    /// Request a new access token using the client credentials grant.
    pub async fn token(&self) -> Result<AccessToken, Error> {
        json(
            self.post("token")?
                .form(&[("grant_type", "client_credentials")]),
        )
        .await
    }

    /// Check a token issued to this application.
    pub async fn introspect(&self, token: &str) -> Result<TokenInfo, Error> {
        json(self.post("introspect")?.form(&[("token", token)])).await
    }

    /// Revoke an access token.
    pub async fn revoke(&self, token: &str) -> Result<(), Error> {
        send(self.post("revoke")?.form(&[("token", token)])).await?;
        Ok(())
    }
}
impl Drop for AccessToken {
    fn drop(&mut self) {
        zeroize::Zeroize::zeroize(&mut self.access_token);
    }
}
