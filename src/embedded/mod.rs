//! Service account operations using a build-time verified 1Password core.
mod host;
mod session;
use crate::Error;
pub use session::Account;
use std::sync::OnceLock;
use wasmi::{Config, Engine, Module, StoreLimits, StoreLimitsBuilder};

const CORE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/core.wasm"));
const FUEL: u64 = 5_000_000_000;

fn module() -> Result<&'static Module, Error> {
    static MODULE: OnceLock<Result<Module, ()>> = OnceLock::new();
    if CORE.is_empty() {
        return Err(Error::CoreUnavailable);
    }
    MODULE
        .get_or_init(|| {
            let mut config = Config::default();
            config.consume_fuel(true);
            Module::new(&Engine::new(&config), CORE).map_err(|_| ())
        })
        .as_ref()
        .map_err(|_| Error::CoreFailed)
}

fn limits() -> StoreLimits {
    StoreLimitsBuilder::new()
        .instances(1)
        .tables(1)
        .memories(1)
        .table_elements(100_000)
        .memory_size(256 * 1024 * 1024)
        .build()
}

/// Validate the compiled-in module without credentials or network access.
pub async fn preflight() -> Result<(), Error> {
    tokio::task::spawn_blocking(|| {
        let mut runtime=host::Runtime::new(true)?;
        runtime.call("invoke",zeroize::Zeroizing::new(br#"{"invocation":{"parameters":{"name":"ValidateSecretReference","parameters":{"secret_reference":"op://Vault/Item/password"}}}}"#.to_vec()))?;
        Ok(())
    })
    .await
    .map_err(|_| Error::CoreFailed)?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn verify_build() {
        if CORE.is_empty() {
            assert!(matches!(preflight().await, Err(Error::CoreUnavailable)))
        } else {
            preflight().await.unwrap();
            assert_eq!(module().unwrap().imports().count(), 20);
        }
    }
}
