use crate::{Client, Error, OnePassword, Secret};
use std::{
    collections::{BTreeMap, HashSet},
    fmt,
};

/// A borrowed secret resolver.
#[derive(Clone, Copy)]
pub enum Secrets<'a> {
    /// Resolve through a Connect server.
    Connect(&'a Client),
    #[cfg(feature = "embedded")]
    /// Resolve through an in-process service account.
    Embedded(&'a crate::embedded::Account),
    #[cfg(feature = "service-account")]
    /// Resolve through the official CLI.
    ServiceAccount(&'a crate::ServiceAccount),
}

/// Named secrets with redacted debug output.
pub struct SecretConfig(BTreeMap<String, Secret>);
redacted_debug!(Secrets<'_>, SecretConfig);

impl OnePassword {
    /// Select the configured secret backend.
    pub fn secrets(&self) -> Result<Secrets<'_>, Error> {
        #[cfg(feature = "service-account")]
        if let Ok(service) = self.service_account() {
            if self.connect().is_ok() {
                return Err(Error::AmbiguousBackend);
            }
            return Ok(service.secrets());
        }
        #[cfg(feature = "embedded")]
        if let Ok(account) = self.account() {
            if self.connect().is_ok() {
                return Err(Error::AmbiguousBackend);
            }
            return Ok(account.secrets());
        }
        Ok(self.connect()?.secrets())
    }
}

impl Client {
    /// Use Connect for secret lookups and named configuration.
    pub fn secrets(&self) -> Secrets<'_> {
        Secrets::Connect(self)
    }
}

impl Secrets<'_> {
    /// Resolve a text reference.
    pub async fn resolve(&self, reference: &str) -> Result<Secret, Error> {
        match self {
            #[cfg(feature = "service-account")]
            Self::ServiceAccount(client) => client.resolve(reference).await,
            #[cfg(feature = "embedded")]
            Self::Embedded(client) => client.resolve(reference).await,
            Self::Connect(client) => client.resolve_secret(reference).await,
        }
    }

    /// Resolve each input in order, preserving individual failures.
    pub async fn resolve_many<I, S>(&self, references: I) -> Vec<Result<Secret, Error>>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        match self {
            #[cfg(feature = "service-account")]
            Self::ServiceAccount(client) => client.resolve_many(references).await,
            #[cfg(feature = "embedded")]
            Self::Embedded(client) => client.resolve_many(references).await,
            Self::Connect(client) => client.resolve_many(references).await,
        }
    }

    /// Resolve all named references or return an error without partial output.
    /// Names must be portable environment keys and unique ignoring ASCII case.
    pub async fn resolve_config<I, K, V>(&self, entries: I) -> Result<SecretConfig, Error>
    where
        I: IntoIterator<Item = (K, V)>,
        K: AsRef<str>,
        V: AsRef<str>,
    {
        let mut names = Vec::new();
        let mut seen = HashSet::new();
        let mut references = Vec::new();
        for (name, reference) in entries {
            let name = name.as_ref();
            if name.is_empty()
                || name.as_bytes()[0].is_ascii_digit()
                || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                || !seen.insert(name.to_ascii_uppercase())
            {
                return Err(Error::InvalidConfig);
            }
            names.push(name.to_owned());
            references.push(reference);
        }
        let results = self.resolve_many(references).await;
        let mut config = BTreeMap::new();
        for (name, result) in names.into_iter().zip(results) {
            let secret = result?;
            if secret.expose().contains('\0') {
                return Err(Error::InvalidConfig);
            }
            config.insert(name, secret);
        }
        Ok(SecretConfig(config))
    }
}

impl SecretConfig {
    /// Borrow a secret by exact configuration key.
    pub fn get(&self, name: &str) -> Result<&Secret, Error> {
        self.0.get(name).ok_or(Error::NotFound)
    }

    #[cfg(feature = "injection")]
    /// Set variables only on this child command. Its environment will contain plaintext.
    /// Call env_clear first if the child should not inherit the parent environment.
    pub fn apply_to(&self, command: &mut tokio::process::Command) {
        command.envs(self.0.iter().map(|(key, value)| (key, value.expose())));
    }
}

/// Startup validation failures keyed by zero-based input position.
/// Neither references nor resolved values are retained.
#[derive(Debug)]
pub struct ValidationErrors(Vec<(usize, Error)>);

impl ValidationErrors {
    /// Each failing input index and the corresponding API or validation error.
    pub fn failures(&self) -> &[(usize, Error)] {
        &self.0
    }
}

impl fmt::Display for ValidationErrors {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} required secret(s) unavailable", self.0.len())
    }
}
impl std::error::Error for ValidationErrors {}

impl Secrets<'_> {
    /// Read every required secret, rejecting missing and empty values.
    /// Whitespace is significant. Successful values are discarded after validation.
    pub async fn validate<I, S>(&self, references: I) -> Result<(), ValidationErrors>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut failures = Vec::new();
        for (index, result) in self.resolve_many(references).await.into_iter().enumerate() {
            match result {
                Ok(secret) if secret.expose().is_empty() => {
                    failures.push((index, Error::MissingValue))
                }
                Err(error) => failures.push((index, error)),
                Ok(_) => {}
            }
        }
        if failures.is_empty() {
            Ok(())
        } else {
            Err(ValidationErrors(failures))
        }
    }
}
