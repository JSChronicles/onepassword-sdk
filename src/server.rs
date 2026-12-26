use super::{Client, Error, json, send};
use crate::RequestBuilder;
use reqwest::Method;
use serde::Deserialize;
use serde_json::Value;

/// Server version and dependency status.
#[derive(Deserialize)]
pub struct Health {
    /// Connect server name.
    pub name: String,
    /// Running version.
    pub version: String,
    /// Health details for individual services.
    #[serde(default)]
    pub dependencies: Vec<Value>,
}

impl Client {
    fn public_get(&self, endpoint: &str) -> Result<RequestBuilder, Error> {
        let mut url = self.base.clone();
        url.path_segments_mut()
            .map_err(|_| Error::InvalidHost)?
            .pop_if_empty()
            .push(endpoint);
        Ok(RequestBuilder(self.http.get(url), self.retries))
    }

    /// Check server liveness without transmitting credentials.
    pub async fn heartbeat(&self) -> Result<(), Error> {
        send(self.public_get("heartbeat")?).await?;
        Ok(())
    }

    /// Get server and dependency health.
    pub async fn health(&self) -> Result<Health, Error> {
        json(self.public_get("health")?).await
    }

    /// Retrieve metrics in Prometheus text format.
    pub async fn metrics(&self) -> Result<String, Error> {
        Ok(send(self.public_get("metrics")?).await?.text().await?)
    }

    /// Read one authenticated page of API activity. Records may contain private metadata.
    pub async fn activity(&self, limit: u32, offset: u32) -> Result<Vec<Value>, Error> {
        json(
            self.request(Method::GET, &["activity"])?
                .query(&[("limit", limit), ("offset", offset)]),
        )
        .await
    }
}
