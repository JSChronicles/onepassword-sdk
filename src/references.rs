use crate::{Client, Error, Secret, unique};
use serde_json::Value;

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
    /// File attachments and query attributes are unsupported.
    ///
    /// ```no_run
    /// # async fn example(client: &onepassword_sdk::Client) -> Result<(), onepassword_sdk::Error> {
    /// let token = client.resolve_secret("op://Dev/Deploy/API token").await?;
    /// # Ok(()) }
    /// ```
    pub async fn resolve_secret(&self, reference: &str) -> Result<Secret, Error> {
        let key = Reference::parse(reference)?;
        let vault = unique(
            self.vaults()
                .list()
                .await?
                .into_iter()
                .filter(|vault| matches_name(key.vault, &vault.id, Some(&vault.name))),
        )?;
        let items = self.items(&vault.id);
        let summary = unique(
            items
                .list()
                .await?
                .into_iter()
                .filter(|item| matches_name(key.item, &item.id, Some(&item.title))),
        )?;
        let item = items.get_summary(&summary).await?;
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
        item.into_secret(|field| {
            section_id.as_deref().is_none_or(|id| {
                field.metadata.get("section").and_then(|s| s["id"].as_str()) == Some(id)
            }) && matches_name(
                key.field,
                &field.id,
                field.metadata.get("label").and_then(Value::as_str),
            )
        })
    }
}
