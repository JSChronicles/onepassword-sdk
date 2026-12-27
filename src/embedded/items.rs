use super::{Account, Error, Response};
use serde_json::{Value, json};
use std::fmt;
/// Item operations using the pinned SDK's JSON schemas.
pub struct Items<'a>(&'a Account);
redacted_debug!(Items<'_>);
impl Account {
    /// Access items for this service account.
    pub fn items(&self) -> Items<'_> {
        Items(self)
    }
}
impl Items<'_> {
    /// List overviews with zero or more ItemListFilter entries.
    pub async fn list(&self, vault_id: &str, filters: &[Value]) -> Result<Response, Error> {
        self.0
            .resource("ItemsList", json!({"vault_id":vault_id,"filters":filters}))
            .await
    }
    /// Read the full item and all fields.
    pub async fn get(&self, vault_id: &str, item_id: &str) -> Result<Response, Error> {
        self.0
            .resource("ItemsGet", json!({"vault_id":vault_id,"item_id":item_id}))
            .await
    }
    /// Read several items in one vault.
    pub async fn get_all(&self, vault_id: &str, item_ids: &[&str]) -> Result<Response, Error> {
        self.0
            .resource(
                "ItemsGetAll",
                json!({"vault_id":vault_id,"item_ids":item_ids}),
            )
            .await
    }
    /// Create an item using ItemCreateParams.
    pub async fn create(&self, params: &Value) -> Result<Response, Error> {
        self.0
            .resource("ItemsCreate", json!({"params":params}))
            .await
    }
    /// Create multiple items. Check individual results.
    pub async fn create_all(&self, vault_id: &str, params: &[Value]) -> Result<Response, Error> {
        self.0
            .resource(
                "ItemsCreateAll",
                json!({"vault_id":vault_id,"params":params}),
            )
            .await
    }
    /// Save a full item, including its version and edited fields.
    pub async fn put(&self, item: &Value) -> Result<Response, Error> {
        self.0.resource("ItemsPut", json!({"item":item})).await
    }
    /// Archive one item.
    pub async fn archive(&self, vault_id: &str, item_id: &str) -> Result<(), Error> {
        self.0
            .resource(
                "ItemsArchive",
                json!({"vault_id":vault_id,"item_id":item_id}),
            )
            .await
            .map(drop)
    }
    /// Delete one item.
    pub async fn delete(&self, vault_id: &str, item_id: &str) -> Result<(), Error> {
        self.0
            .resource(
                "ItemsDelete",
                json!({"vault_id":vault_id,"item_id":item_id}),
            )
            .await
            .map(drop)
    }
    /// Delete multiple items. Check individual results.
    pub async fn delete_all(&self, vault_id: &str, item_ids: &[&str]) -> Result<Response, Error> {
        self.0
            .resource(
                "ItemsDeleteAll",
                json!({"vault_id":vault_id,"item_ids":item_ids}),
            )
            .await
    }
    /// Attach FileCreateParams containing base64 content and section and field IDs.
    pub async fn attach(&self, item: &Value, file_params: &Value) -> Result<Response, Error> {
        self.0
            .resource(
                "ItemsFilesAttach",
                json!({"item":item,"file_params":file_params}),
            )
            .await
    }
    /// Delete an attachment from an item.
    pub async fn delete_file(
        &self,
        item: &Value,
        section_id: &str,
        field_id: &str,
    ) -> Result<Response, Error> {
        self.0
            .resource(
                "ItemsFilesDelete",
                json!({"item":item,"section_id":section_id,"field_id":field_id}),
            )
            .await
    }
    /// Replace a document using a name and base64 content.
    pub async fn replace_document(
        &self,
        item: &Value,
        doc_params: &Value,
    ) -> Result<Response, Error> {
        self.0
            .resource(
                "ItemsFilesReplaceDocument",
                json!({"item":item,"doc_params":doc_params}),
            )
            .await
    }
    /// Get the sharing policy.
    pub async fn share_policy(&self, vault_id: &str, item_id: &str) -> Result<Response, Error> {
        self.0
            .resource(
                "ItemsSharesGetAccountPolicy",
                json!({"vault_id":vault_id,"item_id":item_id}),
            )
            .await
    }
    /// Validate sharing recipients against a policy.
    pub async fn validate_recipients(
        &self,
        policy: &Value,
        recipients: &[&str],
    ) -> Result<Response, Error> {
        self.0
            .resource(
                "ItemsSharesValidateRecipients",
                json!({"policy":policy,"recipients":recipients}),
            )
            .await
    }
    /// Create a share link using the account policy and sharing parameters.
    pub async fn share(
        &self,
        item: &Value,
        policy: &Value,
        params: &Value,
    ) -> Result<Response, Error> {
        self.0
            .resource(
                "ItemsSharesCreate",
                json!({"item":item,"policy":policy,"params":params}),
            )
            .await
    }
}
impl Items<'_> {
    /// Download a file by FileAttributes and decode the base64 response.
    pub async fn read_file(
        &self,
        vault_id: &str,
        item_id: &str,
        attr: &Value,
    ) -> Result<zeroize::Zeroizing<Vec<u8>>, Error> {
        use base64::{Engine, engine::general_purpose::STANDARD};
        let output = self
            .0
            .resource(
                "ItemsFilesRead",
                json!({"vault_id":vault_id,"item_id":item_id,"attr":attr}),
            )
            .await?;
        let mut bytes = zeroize::Zeroizing::new(Vec::new());
        STANDARD
            .decode_vec(output.decode::<&str>()?, &mut bytes)
            .map_err(|_| Error::Decode)?;
        Ok(bytes)
    }
}
impl Response {
    /// Look up a unique field value by exact ID and optional section in a full item.
    pub fn field(&self, id: &str, section: Option<&str>) -> Result<crate::Secret, Error> {
        #[derive(serde::Deserialize)]
        struct Item {
            fields: Vec<Field>,
        }
        #[derive(serde::Deserialize)]
        struct Field {
            id: String,
            #[serde(rename = "sectionId")]
            section: Option<String>,
            value: String,
        }
        impl Drop for Field {
            fn drop(&mut self) {
                zeroize::Zeroize::zeroize(&mut self.value)
            }
        }
        let mut field =
            crate::unique(self.decode::<Item>()?.fields.into_iter().filter(|f| {
                f.id == id && section.is_none_or(|s| f.section.as_deref() == Some(s))
            }))?;
        Ok(crate::Secret(std::mem::take(&mut field.value)))
    }
}
#[tokio::test]
async fn binary_attachment() {
    let account = Account::fixture(|body| {
        assert_eq!(
            body["invocation"]["parameters"],
            json!({"name":"ItemsFilesRead","parameters":{"vault_id":"v","item_id":"i","attr":{"id":"a"}}})
        );
        Ok(br#""AAH/""#.to_vec().into())
    });
    assert_eq!(
        &*account
            .items()
            .read_file("v", "i", &json!({"id":"a"}))
            .await
            .unwrap(),
        &[0, 1, 255]
    );
}
