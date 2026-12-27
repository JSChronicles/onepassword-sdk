use super::{Client, Error, filtered, json, send};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Item summary or full item. Serialization includes secrets.
#[derive(Serialize, Deserialize)]
pub struct Item {
    /// Item ID assigned by Connect.
    pub id: String,
    /// Display title.
    pub title: String,
    /// Category such as LOGIN.
    pub category: crate::Category,
    /// Full item fields, omitted from summaries.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<Field>,
    /// Remaining properties including vault, tags, sections and URLs.
    #[serde(flatten)]
    pub metadata: Map<String, Value>,
}

/// A Connect field. Its value and metadata may contain secrets.
#[derive(Serialize, Deserialize)]
pub struct Field {
    /// Field identifier.
    pub id: String,
    /// Field type such as CONCEALED.
    #[serde(rename = "type")]
    pub kind: crate::FieldKind,
    /// Plaintext value if returned.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// Additional properties including label, section and purpose.
    #[serde(flatten)]
    pub metadata: Map<String, Value>,
}

impl Client {
    /// List summaries, optionally matching an exact title.
    pub async fn list_items(&self, vault: &str, title: Option<&str>) -> Result<Vec<Item>, Error> {
        let request = self.request(Method::GET, &["vaults", vault, "items"])?;
        json(filtered(request, "title", title)).await
    }

    /// Fetch a full item, including secret fields.
    pub async fn get_item(&self, vault: &str, item: &str) -> Result<Item, Error> {
        let result: Item =
            json(self.request(Method::GET, &["vaults", vault, "items", item])?).await?;
        if result.id != item
            || result
                .metadata
                .get("vault")
                .is_some_and(|parent| parent.get("id").and_then(Value::as_str) != Some(vault))
        {
            return Err(Error::LookupMismatch);
        }
        Ok(result)
    }

    /// Create an item from a Connect FullItem object including vault.id and category.
    pub async fn create_item(&self, vault: &str, body: &Value) -> Result<Item, Error> {
        json(
            self.request(Method::POST, &["vaults", vault, "items"])?
                .json(body),
        )
        .await
    }

    /// Replace a full item. Omitted fields may be lost.
    pub async fn update_item(&self, vault: &str, item: &Item) -> Result<Item, Error> {
        json(
            self.request(Method::PUT, &["vaults", vault, "items", &item.id])?
                .json(item),
        )
        .await
    }

    /// Apply a sequence of Connect JSON Patch operations.
    pub async fn patch_item(
        &self,
        vault: &str,
        item: &str,
        operations: &[Value],
    ) -> Result<Item, Error> {
        json(
            self.request(Method::PATCH, &["vaults", vault, "items", item])?
                .json(operations),
        )
        .await
    }

    /// Delete the specified item.
    pub async fn delete_item(&self, vault: &str, item: &str) -> Result<(), Error> {
        send(self.request(Method::DELETE, &["vaults", vault, "items", item])?).await?;
        Ok(())
    }
}

/// Owned field value with redacted Debug output. The owned buffer is zeroized on drop.
pub struct Secret(pub(crate) String);

impl Secret {
    /// Borrow the plaintext to pass it to another API.
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// Transfer ownership of the plaintext without copying it.
    /// The caller then owns cleanup of the returned string.
    pub fn into_inner(mut self) -> String {
        std::mem::take(&mut self.0)
    }
}

impl Item {
    pub(crate) fn into_secret(self, matches: impl Fn(&Field) -> bool) -> Result<Secret, Error> {
        let mut field = super::unique(self.fields.into_iter().filter(matches))?;
        field.value.take().map(Secret).ok_or(Error::MissingValue)
    }

    /// Find one field by ID. This operates locally on a full item.
    pub fn field(&self, id: &str) -> Result<&Field, Error> {
        super::unique(self.fields.iter().filter(|field| field.id == id))
    }

    /// Find one field by exact label across all sections.
    pub fn field_by_label(&self, label: &str) -> Result<&Field, Error> {
        super::unique(
            self.fields
                .iter()
                .filter(|field| field.metadata.get("label").and_then(Value::as_str) == Some(label)),
        )
    }

    /// Borrow the login username without making another request.
    pub fn username(&self) -> Result<&str, Error> {
        self.login_value("USERNAME", "username")
    }

    /// Borrow the login password. Avoid logging the returned plaintext.
    pub fn password(&self) -> Result<&str, Error> {
        self.login_value("PASSWORD", "password")
    }

    fn login_value(&self, purpose: &str, id: &str) -> Result<&str, Error> {
        let field = super::unique(self.fields.iter().filter(|field| {
            match field.metadata.get("purpose").and_then(Value::as_str) {
                None | Some("") => field.id == id,
                Some(actual) => actual == purpose,
            }
        }))?;
        field.value.as_deref().ok_or(Error::MissingValue)
    }
}

impl Client {
    /// Scope item operations to a vault ID without sending a request.
    pub fn items<'a>(&'a self, vault: &'a str) -> Items<'a> {
        Items {
            client: self,
            vault,
        }
    }

    /// Read one field by vault, item and field IDs in a single request.
    pub async fn read_secret(&self, vault: &str, item: &str, field: &str) -> Result<Secret, Error> {
        let full = self.get_item(vault, item).await?;
        full.into_secret(|entry| entry.id == field)
    }
}

/// Item operations scoped to a vault. The handle borrows the existing client.
#[derive(Clone, Copy)]
pub struct Items<'a> {
    pub(crate) client: &'a Client,
    pub(crate) vault: &'a str,
}

impl Items<'_> {
    /// List summaries without downloading secret fields.
    pub async fn list(&self) -> Result<Vec<Item>, Error> {
        self.client.list_items(self.vault, None).await
    }

    /// Retrieve a full item by ID.
    pub async fn get(&self, id: &str) -> Result<Item, Error> {
        self.client.get_item(self.vault, id).await
    }

    /// Resolve an exact, unique title and fetch the full item in two requests.
    pub async fn by_title(&self, title: &str) -> Result<Item, Error> {
        let summaries = self.client.list_items(self.vault, Some(title)).await?;
        let summary = super::unique(summaries.into_iter().filter(|item| item.title == title))?;
        self.get_summary(&summary).await
    }

    pub(crate) async fn get_summary(&self, summary: &Item) -> Result<Item, Error> {
        let item = self.get(&summary.id).await?;
        if item.title != summary.title {
            return Err(Error::LookupMismatch);
        }
        Ok(item)
    }

    /// Create a login with username and concealed password fields.
    pub async fn create_login(
        &self,
        title: &str,
        username: &str,
        password: &str,
    ) -> Result<Item, Error> {
        self.create(&crate::NewItem::login(title, username, password))
            .await
    }

    /// Replace only the title, preserving all other fields.
    pub async fn rename(&self, id: &str, title: &str) -> Result<Item, Error> {
        let patch = serde_json::json!({"op":"replace","path":"/title","value":title});
        self.client.patch_item(self.vault, id, &[patch]).await
    }

    /// Delete an item by ID from this vault.
    pub async fn delete(&self, id: &str) -> Result<(), Error> {
        self.client.delete_item(self.vault, id).await
    }
}
impl Drop for Field {
    fn drop(&mut self) {
        zeroize::Zeroize::zeroize(&mut self.value);
    }
}

impl zeroize::Zeroize for Secret {
    fn zeroize(&mut self) {
        self.0.zeroize();
    }
}
impl zeroize::ZeroizeOnDrop for Secret {}
impl Drop for Secret {
    fn drop(&mut self) {
        zeroize::Zeroize::zeroize(self);
    }
}
