use super::{
    CORE, Error,
    host::{Bytes, Runtime},
};
use serde::Serialize;
use std::{
    fmt,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::oneshot;
use zeroize::Zeroizing;

/// A lazy service account. Clones share one idle session.
/// Concurrent calls can initialize independent sessions.
#[derive(Clone)]
pub struct Account(Arc<State>);
redacted_debug!(Account);
struct State {
    token: Zeroizing<String>,
    timeout: Duration,
    idle: Mutex<Option<Session>>,
    #[cfg(test)]
    fixture: Option<fn(serde_json::Value) -> Result<Bytes, Error>>,
}
struct Session {
    runtime: Runtime,
    id: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Config<'a> {
    service_account_token: &'a str,
    programming_language: &'static str,
    sdk_version: &'static str,
    integration_name: &'static str,
    integration_version: &'static str,
    request_library_name: &'static str,
    request_library_version: &'static str,
    os: &'static str,
    os_version: &'static str,
    architecture: &'static str,
    #[serde(rename = "account_name")]
    account_name: Option<&'static str>,
}

fn encode(config: &impl Serialize) -> Result<Bytes, Error> {
    let mut bytes = Bytes::default();
    serde_json::to_writer(&mut *bytes, config).map_err(|_| Error::InvalidConfig)?;
    Ok(bytes)
}

impl Session {
    fn start(token: &str, cancel: oneshot::Receiver<()>) -> Result<Self, Error> {
        let mut runtime = Runtime::new(false)?;
        runtime.cancellation(cancel);
        let config = Config {
            service_account_token: token,
            programming_language: "Rust",
            sdk_version: "0050001",
            integration_name: env!("CARGO_PKG_NAME"),
            integration_version: env!("CARGO_PKG_VERSION"),
            request_library_name: "reqwest",
            request_library_version: "0.13",
            os: std::env::consts::OS,
            os_version: "0.0.0",
            architecture: std::env::consts::ARCH,
            account_name: None,
        };
        let result = runtime.call("init_client", encode(&config)?)?;
        let id = serde_json::from_slice(&result).map_err(|_| Error::Decode)?;
        Ok(Self { runtime, id })
    }
    fn release(mut self) -> Result<(), Error> {
        self.runtime.call("release_client", encode(&self.id)?)?;
        Ok(())
    }
}

#[derive(Serialize)]
struct Envelope<P> {
    invocation: Invocation<P>,
}
#[derive(Serialize)]
struct Invocation<P> {
    #[serde(rename = "clientId", skip_serializing_if = "Option::is_none")]
    client_id: Option<u64>,
    parameters: Parameters<P>,
}
#[derive(Serialize)]
struct Parameters<P> {
    name: &'static str,
    parameters: P,
}
pub(super) fn request(
    id: Option<u64>,
    name: &'static str,
    parameters: impl Serialize,
) -> Result<Bytes, Error> {
    encode(&Envelope {
        invocation: Invocation {
            client_id: id,
            parameters: Parameters { name, parameters },
        },
    })
}

impl Account {
    pub(super) async fn invoke(
        &self,
        name: &'static str,
        params: impl Serialize + Send + 'static,
    ) -> Result<Bytes, Error> {
        #[cfg(test)]
        if let Some(fixture) = self.0.fixture {
            return fixture(serde_json::from_slice(&request(Some(7), name, params)?).unwrap());
        }
        self.run(move |session| {
            let input = request(Some(session.id), name, params)?;
            session.runtime.call("invoke", input)
        })
        .await
    }
    #[cfg(test)]
    pub(super) fn fixture(handler: fn(serde_json::Value) -> Result<Bytes, Error>) -> Self {
        Self(Arc::new(State {
            token: Zeroizing::default(),
            timeout: Duration::ZERO,
            idle: Mutex::default(),
            fixture: Some(handler),
        }))
    }
    pub(crate) fn new(token: Zeroizing<String>, timeout: Duration) -> Result<Self, Error> {
        if !token.starts_with("ops_")
            || token.len() <= 4
            || !token.bytes().all(|b| b.is_ascii_graphic())
        {
            return Err(Error::InvalidToken);
        }
        if CORE.is_empty() {
            return Err(Error::CoreUnavailable);
        }
        Ok(Self(Arc::new(State {
            token,
            timeout,
            idle: Mutex::new(None),
            #[cfg(test)]
            fixture: None,
        })))
    }

    /// Initialize the session. The core may defer network access until first use.
    pub async fn initialize(&self) -> Result<(), Error> {
        self.run(|_| Ok(())).await
    }

    /// Release the currently idle client. In-flight calls are independent.
    pub async fn release(&self) -> Result<(), Error> {
        let state = self.0.clone();
        tokio::task::spawn_blocking(move || {
            let session = state.idle.lock().map_err(|_| Error::CoreFailed)?.take();
            session.map(Session::release).transpose().map(|_| ())
        })
        .await
        .map_err(|_| Error::CoreFailed)?
    }

    async fn run<T: Send + 'static>(
        &self,
        operation: impl FnOnce(&mut Session) -> Result<T, Error> + Send + 'static,
    ) -> Result<T, Error> {
        let state = self.0.clone();
        blocking(self.0.timeout, move |cancel| {
            let idle = state.idle.lock().map_err(|_| Error::CoreFailed)?.take();
            let mut session = if let Some(mut session) = idle {
                session.runtime.cancellation(cancel);
                session
            } else {
                Session::start(&state.token, cancel)?
            };
            let output = operation(&mut session)?;
            let extra = state
                .idle
                .lock()
                .map_err(|_| Error::CoreFailed)?
                .replace(session);
            if let Some(extra) = extra {
                let _ = extra.release();
            }
            Ok(output)
        })
        .await
    }
}

async fn blocking<T: Send + 'static>(
    timeout: Duration,
    work: impl FnOnce(oneshot::Receiver<()>) -> Result<T, Error> + Send + 'static,
) -> Result<T, Error> {
    if timeout.is_zero() {
        return Err(Error::Timeout);
    }
    let (guard, mut cancel) = oneshot::channel();
    let task = tokio::task::spawn_blocking(move || {
        if cancel.try_recv() != Err(oneshot::error::TryRecvError::Empty) {
            return Err(Error::Timeout);
        }
        work(cancel)
    });
    let result = tokio::time::timeout(timeout, task).await;
    drop(guard);
    result
        .map_err(|_| Error::Timeout)?
        .map_err(|_| Error::CoreFailed)?
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn synthetic_token() {
        if CORE.is_empty() {
            return;
        }
        let account = crate::OnePassword::builder()
            .service_account("ops_invalid")
            .build()
            .unwrap();
        let account = account.account().unwrap();
        let result = account.initialize().await;
        assert!(matches!(result, Err(Error::InvalidToken)));
        account.release().await.unwrap();
    }
}

#[tokio::test]
async fn abort_signals_running_host() {
    let (started, ready) = oneshot::channel();
    let (done, finished) = oneshot::channel();
    let handle = tokio::spawn(blocking(Duration::from_secs(10), move |cancel| {
        started.send(()).unwrap();
        assert!(cancel.blocking_recv().is_err());
        done.send(()).unwrap();
        Ok(())
    }));
    ready.await.unwrap();
    handle.abort();
    assert!(handle.await.unwrap_err().is_cancelled());
    tokio::time::timeout(Duration::from_secs(2), finished)
        .await
        .unwrap()
        .unwrap();
}

#[tokio::test]
async fn cloned_accounts_reuse_idle_store() {
    if CORE.is_empty() {
        return;
    }
    let account = Account::new(
        Zeroizing::new("ops_fixture".to_owned()),
        Duration::from_secs(10),
    )
    .unwrap();
    // Seed an offline store to exercise checkout and return without signing in.
    let runtime = tokio::task::spawn_blocking(|| Runtime::new(true))
        .await
        .unwrap()
        .unwrap();
    *account.0.idle.lock().unwrap() = Some(Session { runtime, id: 42 });
    for client in [&account, &account.clone()] {
        client
            .run(|session| {
                assert_eq!(session.id, 42);
                let params = serde_json::json!({"secret_reference":"op://Dev/test/password"});
                session
                    .runtime
                    .call("invoke", request(None, "ValidateSecretReference", params)?)?;
                Ok(())
            })
            .await
            .unwrap();
    }
    let _ = account.release().await;
    assert!(account.0.idle.lock().unwrap().is_none());
}
