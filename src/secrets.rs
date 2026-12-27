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
}

/// Named secrets with redacted debug output.
pub struct SecretConfig(BTreeMap<String, Secret>);
redacted_debug!(Secrets<'_>, SecretConfig);

impl OnePassword {
    /// Select the configured secret backend.
    pub fn secrets(&self) -> Result<Secrets<'_>, Error> {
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
