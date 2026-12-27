use super::{Account, Error, Response};
use serde_json::{Value, json};
use std::fmt;

/// Vault operations using the official SDK's JSON parameter schemas.
pub struct Vaults<'a>(&'a Account);
redacted_debug!(Vaults<'_>);

impl Account {
    /// Manage vaults subject to the service account's permissions.
    pub fn vaults(&self) -> Vaults<'_> {
        Vaults(self)
    }
}
impl Vaults<'_> {
    /// List vault overviews and optionally decrypt details.
    pub async fn list(&self, decrypt_details: bool) -> Result<Response, Error> {
        self.0
            .resource(
                "VaultsList",
                json!({"params":{"decryptDetails":decrypt_details}}),
            )
            .await
    }
    /// Read an overview by vault ID.
    pub async fn overview(&self, id: &str) -> Result<Response, Error> {
        self.0
            .resource("VaultsGetOverview", json!({"vault_id":id}))
            .await
    }
    /// Retrieve a vault, optionally including accessors.
    pub async fn get(&self, id: &str, accessors: bool) -> Result<Response, Error> {
        self.0
            .resource(
                "VaultsGet",
                json!({"vault_id":id,"vault_params":{"accessors":accessors}}),
            )
            .await
    }
    /// Create a vault from VaultCreateParams, including a title.
    pub async fn create(&self, params: &Value) -> Result<Response, Error> {
        self.0
            .resource("VaultsCreate", json!({"params":params}))
            .await
    }
    /// Change a title or description using VaultUpdateParams.
    pub async fn update(&self, id: &str, params: &Value) -> Result<Response, Error> {
        self.0
            .resource("VaultsUpdate", json!({"vault_id":id,"params":params}))
            .await
    }
    /// Delete the specified vault.
    pub async fn delete(&self, id: &str) -> Result<(), Error> {
        self.0
            .resource("VaultsDelete", json!({"vault_id":id}))
            .await
            .map(drop)
    }
    /// Grant access from a list of GroupAccess records.
    pub async fn grant_groups(&self, id: &str, groups: &[Value]) -> Result<(), Error> {
        self.0
            .resource(
                "VaultsGrantGroupPermissions",
                json!({"vault_id":id,"group_permissions_list":groups}),
            )
            .await
            .map(drop)
    }
    /// Update permissions from GroupVaultAccess records.
    pub async fn update_groups(&self, groups: &[Value]) -> Result<(), Error> {
        self.0
            .resource(
                "VaultsUpdateGroupPermissions",
                json!({"group_permissions_list":groups}),
            )
            .await
            .map(drop)
    }
    /// Remove a group's access.
    pub async fn revoke_group(&self, id: &str, group_id: &str) -> Result<(), Error> {
        self.0
            .resource(
                "VaultsRevokeGroupPermissions",
                json!({"vault_id":id,"group_id":group_id}),
            )
            .await
            .map(drop)
    }
}

#[tokio::test]
async fn get_with_accessors() {
    let account = Account::fixture(|body| {
        assert_eq!(
            body,
            json!({"invocation":{"clientId":7,"parameters":{"name":"VaultsGet","parameters":{"vault_id":"v","vault_params":{"accessors":true}}}}})
        );
        Ok(br#"{"title":"example"}"#.to_vec().into())
    });
    let vault = account.vaults().get("v", true).await.unwrap();
    assert_eq!(vault.decode::<Value>().unwrap()["title"], "example");
}
