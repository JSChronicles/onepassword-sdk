use crate::{Error, Item, Secret, Secrets, Vault, validate_id};
use serde::de::DeserializeOwned;
use std::{
    collections::HashMap, env, fmt, path::PathBuf, process::Stdio, sync::Arc, time::Duration,
};
use tokio::{io::AsyncReadExt, process::Command};
use zeroize::Zeroizing;

/// Read-only service account access through the official 1Password CLI v2.
/// The token is passed only via the child environment. Use a trusted PATH or
/// pin the executable with the SDK builder. Each call starts a new process.
#[derive(Clone)]
pub struct ServiceAccount {
    token: Arc<Zeroizing<String>>,
    executable: PathBuf,
    timeout: Duration,
}
redacted_debug!(ServiceAccount);

impl ServiceAccount {
    /// Use op on PATH with a 30-second timeout.
    pub fn new(token: &str) -> Result<Self, Error> {
        Self::configured(
            Zeroizing::new(token.to_owned()),
            None,
            Duration::from_secs(30),
        )
    }

    pub(crate) fn configured(
        token: Zeroizing<String>,
        path: Option<PathBuf>,
        timeout: Duration,
    ) -> Result<Self, Error> {
        if token.is_empty() || !token.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(Error::InvalidToken);
        }
        if let Some(path) = &path {
            if !path.is_absolute() {
                return Err(Error::CliUnavailable);
            }
            #[cfg(windows)]
            if !path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
            {
                return Err(Error::CliUnavailable);
            }
        }
        Ok(Self {
            token: Arc::new(token),
            executable: path.unwrap_or_else(|| if cfg!(windows) { "op.exe" } else { "op" }.into()),
            timeout,
        })
    }

    /// Select this backend even when Connect is configured too.
    pub fn secrets(&self) -> Secrets<'_> {
        Secrets::ServiceAccount(self)
    }

    async fn run(&self, args: &[&str]) -> Result<Zeroizing<Vec<u8>>, Error> {
        let mut cmd = Command::new(&self.executable);
        cmd.args(args)
            .kill_on_drop(true)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .stdout(Stdio::piped())
            .env_clear();
        // Do not inherit Connect credentials, interactive sessions or unrelated secrets.
        for key in [
            "PATH",
            "HOME",
            "USERPROFILE",
            "LOCALAPPDATA",
            "APPDATA",
            "SystemRoot",
            "TEMP",
            "TMP",
            "TMPDIR",
            "XDG_CONFIG_HOME",
            "LANG",
        ] {
            if let Some(value) = env::var_os(key) {
                cmd.env(key, value);
            }
        }
        cmd.env("OP_SERVICE_ACCOUNT_TOKEN", self.token.as_str())
            .env("OP_CACHE", "false")
            .env("OP_BIOMETRIC_UNLOCK_ENABLED", "false");
        #[cfg(windows)]
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
        tokio::time::timeout(self.timeout, async {
            let mut child = cmd.spawn().map_err(|_| Error::CliUnavailable)?;
            let mut output = Zeroizing::new(Vec::new());
            let stdout = child.stdout.take().ok_or(Error::CliUnavailable)?;
            const MAX_BYTES: u64 = 16 * 1024 * 1024;
            stdout
                .take(MAX_BYTES + 1)
                .read_to_end(&mut output)
                .await
                .map_err(|_| Error::CliUnavailable)?;
            if output.len() as u64 > MAX_BYTES {
                return Err(Error::Decode);
            }
            let status = child.wait().await.map_err(|_| Error::CliUnavailable)?;
            if !status.success() {
                return Err(Error::CliFailed(status.code()));
            }
            Ok(output)
        })
        .await
        .map_err(|_| Error::Timeout)?
    }

    async fn json<T: DeserializeOwned>(&self, args: &[&str]) -> Result<T, Error> {
        let output = self.run(args).await?;
        serde_json::from_slice(&output).map_err(|_| Error::Decode)
    }

    /// Read a UTF-8 secret without trimming any whitespace from the value.
    pub async fn resolve(&self, reference: &str) -> Result<Secret, Error> {
        if !reference.starts_with("op://")
            || reference.chars().any(char::is_control)
            || !(3..=4).contains(
                &reference[5..]
                    .split('?')
                    .next()
                    .unwrap_or_default()
                    .split('/')
                    .count(),
            )
            || reference[5..]
                .split('?')
                .next()
                .unwrap_or_default()
                .split('/')
                .any(|part| part.trim().is_empty())
        {
            return Err(Error::InvalidReference);
        }
        let output = self.run(&["read", "--no-newline", reference]).await?;
        Ok(Secret(
            std::str::from_utf8(&output)
                .map_err(|_| Error::Decode)?
                .to_owned(),
        ))
    }

    /// Read references sequentially, reusing successful exact matches for this call.
    pub async fn resolve_many<I, S>(&self, references: I) -> Vec<Result<Secret, Error>>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut seen = HashMap::<String, usize>::new();
        let mut results: Vec<Result<Secret, Error>> = Vec::new();
        for reference in references {
            let key = reference.as_ref();
            let result = if let Some(&index) = seen.get(key) {
                results[index]
                    .as_ref()
                    .map(|s| Secret(s.expose().to_owned()))
                    .map_err(|_| Error::Decode)
            } else {
                let result = self.resolve(key).await;
                if result.is_ok() {
                    seen.insert(key.into(), results.len());
                }
                result
            };
            results.push(result);
        }
        results
    }

    /// List vaults accessible to this service account.
    pub async fn list_vaults(&self) -> Result<Vec<Vault>, Error> {
        self.json(&["vault", "list", "--format=json"]).await
    }
    /// Retrieve a vault by ID.
    pub async fn get_vault(&self, id: &str) -> Result<Vault, Error> {
        cli_id(id)?;
        let vault: Vault = self.json(&["vault", "get", id, "--format=json"]).await?;
        if vault.id != id {
            return Err(Error::LookupMismatch);
        }
        Ok(vault)
    }
    /// List item summaries in a specific vault by ID.
    pub async fn list_items(&self, vault: &str) -> Result<Vec<Item>, Error> {
        cli_id(vault)?;
        let items: Vec<Item> = self
            .json(&["item", "list", "--vault", vault, "--format=json"])
            .await?;
        for item in &items {
            check_vault(item, vault)?;
        }
        Ok(items)
    }
    /// Retrieve an item by vault and item ID. Fields may contain secrets.
    pub async fn get_item(&self, vault: &str, item: &str) -> Result<Item, Error> {
        cli_id(vault)?;
        cli_id(item)?;
        let result: Item = self
            .json(&["item", "get", item, "--vault", vault, "--format=json"])
            .await?;
        if result.id != item {
            return Err(Error::LookupMismatch);
        }
        check_vault(&result, vault)?;
        Ok(result)
    }
}
fn cli_id(id: &str) -> Result<(), Error> {
    if id.starts_with('-') {
        return Err(Error::InvalidId);
    }
    validate_id(id)
}
fn check_vault(item: &Item, vault: &str) -> Result<(), Error> {
    if item
        .metadata
        .get("vault")
        .is_some_and(|v| v["id"].as_str() != Some(vault))
    {
        return Err(Error::LookupMismatch);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn reject_invalid_input_before_launch() {
        assert!(matches!(ServiceAccount::new(""), Err(Error::InvalidToken)));
        let service = ServiceAccount::new("synthetic").unwrap();
        assert!(matches!(
            service.resolve("--help").await,
            Err(Error::InvalidReference)
        ));
        assert!(matches!(
            service.list_items("--help").await,
            Err(Error::InvalidId)
        ));
        assert!(!format!("{service:?}").contains("synthetic"));
        let sdk = crate::OnePassword::builder()
            .connect("https://example.org", "connect")
            .service_account("synthetic")
            .op_path(std::env::current_exe().unwrap())
            .build()
            .unwrap();
        assert!(matches!(sdk.secrets(), Err(Error::AmbiguousBackend)));
    }
}
