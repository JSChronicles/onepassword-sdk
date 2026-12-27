//! Partner billing accounts. Requires a partner bearer token.
use super::{Client, Error, json, send, validate_id};
use crate::RequestBuilder;
use reqwest::Method;
use serde::{Deserialize, Serialize};
use std::fmt;

/// Client bound to one trusted billing server.
#[derive(Clone)]
pub struct PartnershipClient(pub(crate) Client);

/// Account plan for a new subscription.
#[derive(Serialize, Clone, Copy, Debug)]
pub enum Plan {
    /// Individual account.
    #[serde(rename = "I")]
    Individual,
    /// Family account.
    #[serde(rename = "F")]
    Family,
}

/// Parameters for provisioning a billing account.
#[derive(Serialize)]
pub struct NewAccount<'a> {
    /// Partner-assigned identifier, up to 80 letters, digits or hyphens.
    pub customer_account_uid: &'a str,
    /// Plan to provision.
    pub account_type: Plan,
    /// Regional domain enabled for the promotion.
    pub domain: &'a str,
    /// Optional freeze time in RFC 3339 format.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ends_at: Option<&'a str>,
}

/// Billing account details. Treat the activation token as a secret.
#[derive(Deserialize)]
pub struct BillingAccount {
    /// Partner-assigned account ID.
    pub customer_account_uid: String,
    /// Account activation code.
    pub activation_token: Option<String>,
    /// Current billing status.
    pub status: String,
    /// Scheduled freeze time, if any.
    pub ends_at: Option<String>,
    /// Additional properties including plan, domain and member count.
    #[serde(flatten)]
    pub metadata: serde_json::Map<String, serde_json::Value>,
}
redacted_debug!(PartnershipClient, NewAccount<'_>, BillingAccount);

fn validate_uid(uid: &str) -> Result<(), Error> {
    if uid.len() > 80 || uid.contains('_') {
        return Err(Error::InvalidId);
    }
    validate_id(uid)
}

async fn account(req: RequestBuilder, uid: &str) -> Result<BillingAccount, Error> {
    let result: BillingAccount = json(req).await?;
    if result.customer_account_uid != uid {
        return Err(Error::LookupMismatch);
    }
    Ok(result)
}

impl PartnershipClient {
    /// Supply a trusted billing server root and raw partnership token.
    pub fn new(host: &str, token: &str) -> Result<Self, Error> {
        Client::new(host, token).map(Self)
    }

    fn request(&self, method: Method, uid: &str) -> Result<RequestBuilder, Error> {
        validate_uid(uid)?;
        let id = (method != Method::POST).then_some(uid);
        Ok(self
            .0
            .endpoint(
                method,
                &["api", "v1", "partners", "accounts"],
                id.as_slice(),
            )?
            .accept_json())
    }

    /// Provision a billing account.
    pub async fn create(&self, new: &NewAccount<'_>) -> Result<BillingAccount, Error> {
        let uid = new.customer_account_uid;
        account(self.request(Method::POST, uid)?.json(new), uid).await
    }

    /// Fetch an account by its partner-assigned ID.
    pub async fn get(&self, uid: &str) -> Result<BillingAccount, Error> {
        account(self.request(Method::GET, uid)?, uid).await
    }

    /// Set the RFC 3339 time when the account will be frozen.
    pub async fn update_end_date(&self, uid: &str, ends_at: &str) -> Result<BillingAccount, Error> {
        account(
            self.request(Method::PATCH, uid)?
                .json(&serde_json::json!({"ends_at":ends_at})),
            uid,
        )
        .await
    }

    /// Delete the partner billing account.
    pub async fn delete(&self, uid: &str) -> Result<(), Error> {
        send(self.request(Method::DELETE, uid)?).await?;
        Ok(())
    }
}
impl Drop for BillingAccount {
    fn drop(&mut self) {
        zeroize::Zeroize::zeroize(&mut self.activation_token);
    }
}
