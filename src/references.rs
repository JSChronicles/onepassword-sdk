use crate::{Client, Error, Item, Secret, Vault, unique};
use serde_json::Value;
use std::collections::HashMap;

fn attribute(input: &str) -> Result<(&str, Option<&str>), Error> {
    let Some((path, query)) = input.split_once('?') else {
        return Ok((input, None));
    };
    let attr = query
        .strip_prefix("attribute=")
        .or_else(|| query.strip_prefix("attr="))
        .ok_or(Error::InvalidReference)?;
    Ok((path, Some(attr)))
}

struct Reference<'a> {
    vault: &'a str,
    item: &'a str,
    section: Option<&'a str>,
    field: &'a str,
}

impl<'a> Reference<'a> {
    fn parse(input: &'a str) -> Result<Self, Error> {
        let (scheme, path) = input.split_once("://").ok_or(Error::InvalidReference)?;
        if !scheme.eq_ignore_ascii_case("op") {
            return Err(Error::InvalidReference);
        }
        if path.split('/').any(|part| {
            part.trim().is_empty()
                || !part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b' '))
        }) {
            return Err(Error::InvalidReference);
        }
        let mut parts = path.split('/');
        let vault = parts.next().ok_or(Error::InvalidReference)?;
        let item = parts.next().ok_or(Error::InvalidReference)?;
        let field = parts.next_back().ok_or(Error::InvalidReference)?;
        let section = parts.next();
        if parts.next().is_some() {
            return Err(Error::InvalidReference);
        }
        Ok(Self {
            vault,
            item,
            section,
            field,
        })
    }
}

fn matches_name(key: &str, id: &str, label: Option<&str>) -> bool {
    key.eq_ignore_ascii_case(id) || label.is_some_and(|name| key.eq_ignore_ascii_case(name))
}

impl Client {
    /// Resolve a text field by name or ID, with an optional section.
    ///
    /// Accepts `op://vault/item/field` or `op://vault/item/section/field`.
    /// Names use ASCII letters, digits, spaces, periods, underscores and hyphens.
    /// Matches ignore ASCII case. Multiple matches return [Error::Ambiguous].
    /// This lists vaults and item summaries, then fetches one full item.
    /// Prefer [Client::read_secret] for a single request with known IDs.
    /// Supports attribute or attr with value, type, id or purpose.
    /// Use resolve_attachment for binary files.
    ///
    /// ```no_run
    /// # async fn example(client: &onepassword_sdk::Client) -> Result<(), onepassword_sdk::Error> {
    /// let token = client.resolve_secret("op://Dev/Deploy/API token").await?;
    /// # Ok(()) }
    /// ```
    pub async fn resolve_secret(&self, reference: &str) -> Result<Secret, Error> {
        Batch::default().resolve(self, reference).await
    }

    #[cfg(feature = "files")]
    /// Stream a file by name or ID using op://vault/item/file, optionally with ?attr=content.
    pub async fn resolve_attachment(&self, reference: &str) -> Result<crate::Download, Error> {
        let (path, attr) = attribute(reference)?;
        let key = Reference::parse(path)?;
        if key.section.is_some() || !matches!(attr, None | Some("content")) {
            return Err(Error::InvalidReference);
        }
        let mut batch = Batch::default();
        let (vault, item) = batch.lookup(self, &key).await?;
        let file = attachment(item, key.field)?;
        self.stream_file(&vault.id, &item.id, &file.id).await
    }

    /// Resolve references sequentially with one result per input, in order.
    /// Successful lookups are shared only within this call, including full items.
    pub async fn resolve_many<I, S>(&self, references: I) -> Vec<Result<Secret, Error>>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut batch = Batch::default();
        let mut results = Vec::new();
        for reference in references {
            results.push(batch.resolve(self, reference.as_ref()).await);
        }
        results
    }
}

#[derive(Default)]
struct Batch {
    vaults: Option<Vec<Vault>>,
    summaries: HashMap<String, Vec<Item>>,
    full: HashMap<(String, String), Item>,
}

impl Batch {
    async fn lookup(
        &mut self,
        client: &Client,
        key: &Reference<'_>,
    ) -> Result<(&Vault, &Item), Error> {
        if self.vaults.is_none() {
            self.vaults = Some(client.vaults().list().await?);
        }
        let vaults = self.vaults.as_deref().unwrap_or_default();
        let vault = unique(
            vaults
                .iter()
                .filter(|v| matches_name(key.vault, &v.id, Some(&v.name))),
        )?;
        let items = client.items(&vault.id);
        let summaries = match self.summaries.entry(vault.id.clone()) {
            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::hash_map::Entry::Vacant(e) => e.insert(items.list().await?),
        };
        let summary = unique(
            summaries
                .iter()
                .filter(|i| matches_name(key.item, &i.id, Some(&i.title))),
        )?;
        let item = match self.full.entry((vault.id.clone(), summary.id.clone())) {
            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::hash_map::Entry::Vacant(e) => {
                e.insert(items.get_summary(summary).await?)
            }
        };
        if item.title != summary.title {
            return Err(Error::LookupMismatch);
        }
        Ok((vault, item))
    }

    async fn resolve(&mut self, client: &Client, reference: &str) -> Result<Secret, Error> {
        let (path, attr) = attribute(reference)?;
        let key = Reference::parse(path)?;
        let attr = attr.unwrap_or("value");
        match attr {
            "value" | "id" | "purpose" | "type" => {}
            #[cfg(feature = "files")]
            "size" if key.section.is_none() => {
                let (_, item) = self.lookup(client, &key).await?;
                return Ok(Secret(attachment(item, key.field)?.size.to_string()));
            }
            _ => return Err(Error::InvalidReference),
        }
        let (_, item) = self.lookup(client, &key).await?;
        let section_id = key
            .section
            .map(|name| {
                let sections = item
                    .metadata
                    .get("sections")
                    .and_then(Value::as_array)
                    .ok_or(Error::NotFound)?;
                let section = unique(sections.iter().filter(|section| {
                    matches_name(
                        name,
                        section["id"].as_str().unwrap_or_default(),
                        section["label"].as_str(),
                    )
                }))?;
                section["id"]
                    .as_str()
                    .map(str::to_owned)
                    .ok_or(Error::Decode)
            })
            .transpose()?;
        let field = unique(item.fields.iter().filter(|field| {
            section_id.as_deref().is_none_or(|id| {
                field.metadata.get("section").and_then(|s| s["id"].as_str()) == Some(id)
            }) && matches_name(
                key.field,
                &field.id,
                field.metadata.get("label").and_then(Value::as_str),
            )
        }))?;
        let value = match attr {
            "id" => Some(field.id.clone()),
            "purpose" => field
                .metadata
                .get("purpose")
                .and_then(Value::as_str)
                .map(str::to_owned),
            "type" => serde_json::to_value(&field.kind)
                .map_err(|_| Error::Decode)?
                .as_str()
                .map(str::to_owned),
            _ => field.value.clone(),
        };
        value.map(Secret).ok_or(Error::MissingValue)
    }
}

#[cfg(feature = "files")]
fn attachment(item: &Item, key: &str) -> Result<crate::File, Error> {
    let files = item
        .metadata
        .get("files")
        .and_then(Value::as_array)
        .ok_or(Error::NotFound)?;
    let file = unique(files.iter().filter(|file| {
        matches_name(
            key,
            file["id"].as_str().unwrap_or_default(),
            file["name"].as_str(),
        )
    }))?;
    serde_json::from_value(file.clone()).map_err(|_| Error::Decode)
}
