use super::{Account, Error, host::Runtime, session::request};
use crate::{Secret, Secrets};
use serde::Deserialize;
use std::collections::HashMap;

/// Check reference syntax with the official parser, offline.
pub async fn validate_reference(reference: &str) -> Result<(), Error> {
    let input = request(
        None,
        "ValidateSecretReference",
        [("secret_reference", reference)]
            .into_iter()
            .collect::<HashMap<_, _>>(),
    )?;
    tokio::task::spawn_blocking(move || {
        Runtime::new(true)?
            .call("invoke", input)
            .map_err(|_| Error::InvalidReference)?;
        Ok(())
    })
    .await
    .map_err(|_| Error::CoreFailed)?
}

impl Account {
    /// Use the shared configuration, validation and injection API.
    pub fn secrets(&self) -> Secrets<'_> {
        Secrets::Embedded(self)
    }

    /// Resolve a reference, including attributes understood by the pinned core.
    pub async fn resolve(&self, reference: &str) -> Result<Secret, Error> {
        let output = self
            .invoke(
                "SecretsResolve",
                HashMap::from([("secret_reference", reference.to_owned())]),
            )
            .await?;
        serde_json::from_slice(&output)
            .map(Secret)
            .map_err(|_| Error::Decode)
    }

    /// Resolve one batch, preserving order, duplicates and per-reference failures.
    pub async fn resolve_many<I, S>(&self, references: I) -> Vec<Result<Secret, Error>>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let refs: Vec<_> = references
            .into_iter()
            .map(|s| s.as_ref().to_owned())
            .collect();
        if refs.is_empty() {
            return Vec::new();
        }
        let result = self
            .invoke(
                "SecretsResolveAll",
                HashMap::from([("secret_references", refs.clone())]),
            )
            .await;
        match result {
            Ok(bytes) => batch(&refs, &bytes),
            Err(err) => refs.iter().map(|_| Err(err.clone())).collect(),
        }
    }
}

#[derive(Deserialize)]
struct Batch {
    #[serde(rename = "individualResponses")]
    results: HashMap<String, Entry>,
}
#[derive(Deserialize)]
struct Entry {
    content: Option<Resolved>,
    error: Option<Failure>,
}
#[derive(Deserialize)]
struct Resolved {
    #[serde(deserialize_with = "secret")]
    secret: Secret,
}
fn secret<'de, D: serde::Deserializer<'de>>(de: D) -> Result<Secret, D::Error> {
    String::deserialize(de).map(Secret)
}
#[derive(Deserialize)]
struct Failure {
    #[serde(rename = "type")]
    kind: String,
}

fn batch(refs: &[String], bytes: &[u8]) -> Vec<Result<Secret, Error>> {
    let parsed = serde_json::from_slice::<Batch>(bytes).ok();
    refs.iter()
        .map(|key| {
            let entry = parsed
                .as_ref()
                .and_then(|b| b.results.get(key))
                .ok_or(Error::Decode)?;
            match (&entry.content, &entry.error) {
                (Some(result), None) => Ok(Secret(result.secret.expose().to_owned())),
                (None, Some(err)) => Err(match err.kind.as_str() {
                    "parsing" => Error::InvalidReference,
                    "fieldNotFound" | "vaultNotFound" | "itemNotFound" => Error::NotFound,
                    "tooManyVaults" | "tooManyItems" => Error::Ambiguous,
                    _ => Error::CoreFailed,
                }),
                _ => Err(Error::Decode),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mixed_results() {
        let refs = ["b", "a", "b", "c"].map(String::from);
        let results=batch(&refs,br#"{"individualResponses":{"a":{"error":{"type":"parsing"}},"b":{"content":{"secret":" test "}}}}"#);
        for index in [0, 2] {
            assert_eq!(results[index].as_ref().unwrap().expose(), " test ")
        }
        assert!(matches!(results[1], Err(Error::InvalidReference)));
        assert!(matches!(results[3], Err(Error::Decode)));
    }
}

#[tokio::test]
async fn shared_resolver() {
    let account = Account::fixture(|body| {
        let params = &body["invocation"]["parameters"];
        assert_eq!(params["name"], "SecretsResolveAll");
        assert_eq!(
            params["parameters"]["secret_references"],
            serde_json::json!(["op://v/i/p"])
        );
        Ok(br#"{"individualResponses":{"op://v/i/p":{"content":{"secret":"synthetic-plaintext"}}}}"#.to_vec().into())
    });
    let config = account
        .secrets()
        .resolve_config([("TOKEN", "op://v/i/p")])
        .await
        .unwrap();
    account.secrets().validate(["op://v/i/p"]).await.unwrap();
    assert_eq!(config.get("TOKEN").unwrap().expose(), "synthetic-plaintext");
    assert!(!format!("{config:?} {account:?}").contains("synthetic"));
    #[cfg(feature = "injection")]
    {
        let mut command = tokio::process::Command::new("unused");
        config.apply_to(&mut command);
        assert_eq!(command.as_std().get_envs().count(), 1);
    }
}
