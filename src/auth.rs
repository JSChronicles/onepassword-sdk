use crate::{Client, ClientConfig, Error, oauth::OAuthClient};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::Mutex;

#[derive(Clone)]
pub(crate) enum Auth {
    Fixed(Client),
    Managed(Arc<Managed>),
}

pub(crate) struct Managed {
    oauth: OAuthClient,
    config: ClientConfig,
    host: String,
    cached: Mutex<Option<(Instant, Client)>>,
}

impl Auth {
    pub(crate) fn managed(
        host: &str,
        id: &str,
        secret: &str,
        config: ClientConfig,
    ) -> Result<Self, Error> {
        let oauth = OAuthClient::configured(host, id, secret, &config)?;
        Ok(Self::Managed(Arc::new(Managed {
            oauth,
            host: host.into(),
            config,
            cached: Mutex::new(None),
        })))
    }

    pub(crate) async fn client(&self) -> Result<Client, Error> {
        match self {
            Self::Fixed(client) => Ok(client.clone()),
            Self::Managed(state) => {
                // Serialize token issuance only. API requests run after the guard drops.
                let mut cached = state.cached.lock().await;
                if let Some((until, client)) = &*cached
                    && Instant::now() < *until
                {
                    return Ok(client.clone());
                }
                let start = Instant::now();
                let token = state.oauth.token().await?;
                if !token.token_type.eq_ignore_ascii_case("bearer") || token.expires_in == 0 {
                    return Err(Error::InvalidToken);
                }
                let lifetime = Duration::from_secs(token.expires_in);
                let expiry = start.checked_add(lifetime).ok_or(Error::InvalidToken)?;
                if expiry <= Instant::now() {
                    return Err(Error::InvalidToken);
                }
                let renew = expiry - Duration::from_secs(30).min(lifetime / 10);
                let client = state.config.bearer(&state.host, &token.access_token)?;
                *cached = Some((renew, client.clone()));
                Ok(client)
            }
        }
    }
}
