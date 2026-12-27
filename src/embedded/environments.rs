use super::{Account, Error, Response};
use serde_json::{Value, json};
use std::fmt;
/// Environment operations using the pinned SDK's JSON schemas.
pub struct Environments<'a>(&'a Account);
redacted_debug!(Environments<'_>);
impl Account {
    /// Access environments for this service account.
    pub fn environments(&self) -> Environments<'_> {
        Environments(self)
    }
}
impl Environments<'_> {
    /// List accessible environments.
    pub async fn list(&self) -> Result<Response, Error> {
        self.0.resource("EnvironmentsList", json!({})).await
    }
    /// Read by environment name or ID.
    pub async fn get(&self, environment_name_id: &str) -> Result<Response, Error> {
        self.0
            .resource(
                "EnvironmentsGet",
                json!({"environment_name_id":environment_name_id}),
            )
            .await
    }
    /// Create a named environment.
    pub async fn create(&self, environment_name: &str) -> Result<Response, Error> {
        self.0
            .resource(
                "EnvironmentsCreate",
                json!({"environment_name":environment_name}),
            )
            .await
    }
    /// Rename an environment.
    pub async fn edit(&self, environment_name_id: &str, name: &str) -> Result<Response, Error> {
        self.0
            .resource(
                "EnvironmentsEdit",
                json!({"environment_name_id":environment_name_id,"name":name}),
            )
            .await
    }
    /// Delete an environment.
    pub async fn delete(&self, environment_name_id: &str) -> Result<(), Error> {
        self.0
            .resource(
                "EnvironmentsDelete",
                json!({"environment_name_id":environment_name_id}),
            )
            .await
            .map(drop)
    }
    /// Fetch resolved variables for the specified environment ID.
    pub async fn variables(&self, environment_id: &str) -> Result<Response, Error> {
        self.0
            .resource(
                "EnvironmentsGetVariables",
                json!({"environment_id":environment_id}),
            )
            .await
    }
    /// Read a secret. Set reveal only when plaintext is needed.
    pub async fn get_secret(
        &self,
        environment_name_id: &str,
        secret_name: &str,
        reveal: bool,
    ) -> Result<Response, Error> {
        self.0.resource("EnvironmentsGetSecret",json!({"environment_name_id":environment_name_id,"secret_name":secret_name,"reveal":reveal})).await
    }
    /// List secrets with explicit control over plaintext disclosure.
    pub async fn list_secrets(
        &self,
        environment_name_id: &str,
        reveal: bool,
    ) -> Result<Response, Error> {
        self.0
            .resource(
                "EnvironmentsListSecrets",
                json!({"environment_name_id":environment_name_id,"reveal":reveal}),
            )
            .await
    }
    /// Add a secret using CreateEnvironmentSecretInput.
    pub async fn create_secret(
        &self,
        environment_name_id: &str,
        input: &Value,
    ) -> Result<Response, Error> {
        self.0
            .resource(
                "EnvironmentsCreateSecret",
                json!({"environment_name_id":environment_name_id,"input":input}),
            )
            .await
    }
    /// Change a secret using EditEnvironmentSecretInput.
    pub async fn edit_secret(
        &self,
        environment_name_id: &str,
        secret_name: &str,
        input: &Value,
    ) -> Result<Response, Error> {
        self.0.resource("EnvironmentsEditSecret",json!({"environment_name_id":environment_name_id,"secret_name":secret_name,"input":input})).await
    }
    /// Delete a secret.
    pub async fn delete_secret(
        &self,
        environment_name_id: &str,
        secret_name: &str,
    ) -> Result<(), Error> {
        self.0
            .resource(
                "EnvironmentsDeleteSecret",
                json!({"environment_name_id":environment_name_id,"secret_name":secret_name}),
            )
            .await
            .map(drop)
    }
}
#[tokio::test]
async fn concealed_by_request() {
    let account = Account::fixture(|body| {
        assert_eq!(
            body["invocation"]["parameters"],
            json!({"name":"EnvironmentsGetSecret","parameters":{"environment_name_id":"prod","secret_name":"API_KEY","reveal":false}})
        );
        Ok(Default::default())
    });
    account
        .environments()
        .get_secret("prod", "API_KEY", false)
        .await
        .unwrap();
}
