use crate::{Client, Error};
use reqwest::{Response, Url};
use serde::de::DeserializeOwned;
use std::time::Duration;
/// Reusable connection settings. Credentials are supplied at construction time.
#[derive(Clone, Debug)]
pub struct ClientConfig {
    /// Overall request timeout, including the response body. Defaults to 30 seconds.
    pub timeout: Duration,
    /// Additional attempts for transient GET failures. Defaults to zero.
    pub max_retries: u8,
}

impl Default for ClientConfig {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(30),
            max_retries: 0,
        }
    }
}

impl ClientConfig {
    /// Read OP_CONNECT_HOST and OP_CONNECT_TOKEN once and build a client.
    pub fn from_env(&self) -> Result<Client, Error> {
        let read = |key: &'static str| {
            std::env::var(key)
                .map(zeroize::Zeroizing::new)
                .map_err(|_| Error::Environment(key))
        };
        self.bearer(&read("OP_CONNECT_HOST")?, &read("OP_CONNECT_TOKEN")?)
    }

    /// Connect to a trusted server root using a raw Connect token.
    pub fn bearer(&self, host: &str, token: &str) -> Result<Client, Error> {
        let base = server_root(host)?;
        if token.is_empty() || !token.bytes().all(|byte| byte.is_ascii_graphic()) {
            return Err(Error::InvalidToken);
        }
        let token = std::sync::Arc::new(zeroize::Zeroizing::new(token.to_owned()));
        let http = self.http()?;
        Ok(Client {
            http,
            base,
            token,
            retries: self.max_retries,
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

pub(crate) struct RequestBuilder(pub reqwest::RequestBuilder, pub u8);
impl RequestBuilder {
    pub fn query<T: serde::Serialize + ?Sized>(self, query: &T) -> Self {
        Self(self.0.query(query), self.1)
    }
    #[cfg(any(feature = "items", feature = "partnership"))]
    pub fn json<T: serde::Serialize + ?Sized>(self, value: &T) -> Self {
        Self(self.0.json(value), self.1)
    }
    #[cfg(feature = "partnership")]
    pub fn accept_json(self) -> Self {
        Self(
            self.0.header(reqwest::header::ACCEPT, "application/json"),
            self.1,
        )
    }
}
#[cfg(feature = "oauth")]
impl From<reqwest::RequestBuilder> for RequestBuilder {
    fn from(req: reqwest::RequestBuilder) -> Self {
        Self(req, 0)
    }
}

pub(crate) async fn send(request: impl Into<RequestBuilder>) -> Result<Response, Error> {
    let RequestBuilder(builder, retries) = request.into();
    let (http, request) = builder.build_split();
    let mut request = request?;
    let mut attempt = 0;
    loop {
        let next = if request.method() == reqwest::Method::GET && attempt < retries {
            request.try_clone()
        } else {
            None
        };
        #[cfg(feature = "observability")]
        let timing = (request.method().clone(), std::time::Instant::now());
        let response = http.execute(request).await;
        #[cfg(feature = "observability")]
        crate::observability::record(
            &timing.0,
            attempt,
            response.as_ref().ok().map(Response::status),
            timing.1.elapsed(),
        );
        let error = match response {
            Ok(response) if response.status().is_success() => return Ok(response),
            Ok(response) => {
                let status = response.status();
                let retry_after = response
                    .headers()
                    .get(reqwest::header::RETRY_AFTER)
                    .and_then(|h| h.to_str().ok()?.parse::<u64>().ok())
                    .map(Duration::from_secs);
                let diagnostics = diagnostics(response).await;
                let error = Error::Http {
                    diagnostics,
                    status,
                    retry_after,
                };
                if !matches!(status.as_u16(), 429 | 502 | 503 | 504) {
                    return Err(error);
                }
                error
            }
            Err(e) if e.is_connect() || e.is_timeout() => Error::from(e),
            Err(e) => return Err(e.into()),
        };
        let Some(replay) = next else {
            return Err(error);
        };
        let delay = error
            .retry_after()
            .unwrap_or_else(|| Duration::from_millis(200 << attempt.min(5)));
        // Surface long server delays instead of retrying prematurely.
        if delay > Duration::from_secs(30) {
            return Err(error);
        }
        tokio::time::sleep(delay).await;
        attempt += 1;
        request = replay;
    }
}

pub(crate) async fn json<T: DeserializeOwned>(
    request: impl Into<RequestBuilder>,
) -> Result<T, Error> {
    Ok(send(request).await?.json().await?)
}

async fn diagnostics(mut response: reqwest::Response) -> crate::Diagnostics {
    let request_id = ["x-request-id", "request-id"]
        .into_iter()
        .find_map(|h| response.headers().get(h)?.to_str().ok())
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 128
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        })
        .map(str::to_owned);
    let mut diagnostics = crate::Diagnostics {
        request_id,
        code: None,
    };
    const LIMIT: usize = 8192;
    if response.content_length().is_some_and(|n| n > LIMIT as u64) {
        return diagnostics;
    }
    let mut bytes = zeroize::Zeroizing::new(Vec::new());
    loop {
        match response.chunk().await {
            Ok(Some(chunk)) if chunk.len() <= LIMIT - bytes.len() => {
                bytes.extend_from_slice(&chunk)
            }
            Ok(None) => break,
            _ => return diagnostics,
        }
    }
    #[derive(serde::Deserialize)]
    struct Body {
        #[serde(alias = "error")]
        code: crate::ApiCode,
    }
    diagnostics.code = serde_json::from_slice::<Body>(&bytes).ok().map(|b| b.code);
    diagnostics
}
