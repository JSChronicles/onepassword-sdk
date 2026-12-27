//! User lookup and account actions through the Users API v1.
use super::{AdminClient, Error, Page, json, validate_id};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use std::fmt;

/// Account member, including users pending confirmation.
#[derive(Deserialize)]
pub struct User {
    /// User ID.
    pub id: String,
    /// Email address.
    pub email: String,
    /// Display name.
    pub display_name: Option<String>,
    /// ACTIVE or SUSPENDED when applicable.
    pub state: Option<String>,
    /// Additional fields, including creation time and resource path.
    #[serde(flatten)]
    pub metadata: serde_json::Map<String, serde_json::Value>,
}

/// Membership filter for list requests.
#[derive(Clone, Copy, Debug, Serialize)]
pub enum UserFilter {
    /// Active users.
    #[serde(rename = "user.isActive()")]
    Active,
    /// Suspended users.
    #[serde(rename = "user.isSuspended()")]
    Suspended,
}

/// Keep the same filter on subsequent pages.
#[derive(Default, Serialize)]
pub struct UserQuery<'a> {
    /// Optional state filter.
    pub filter: Option<UserFilter>,
    /// Requested page size, up to 1000.
    pub max_page_size: Option<u16>,
    /// Continuation token from the preceding page.
    pub page_token: Option<&'a str>,
}
redacted_debug!(User, UserQuery<'_>);

impl AdminClient {
    /// Stream pages lazily, preserving the filter and requested page size.
    pub fn user_pages<'a>(
        &'a self,
        query: UserQuery<'a>,
    ) -> impl futures_util::Stream<Item = Result<Page<User>, Error>> + 'a {
        let UserQuery {
            filter,
            max_page_size,
            page_token,
        } = query;
        crate::pagination::pages(page_token, move |token| async move {
            self.list_users(&UserQuery {
                filter,
                max_page_size,
                page_token: token.as_deref(),
            })
            .await
        })
    }

    /// List one page of users.
    pub async fn list_users(&self, query: &UserQuery<'_>) -> Result<Page<User>, Error> {
        let req = self
            .client()
            .await?
            .request(Method::GET, &["accounts", &self.account, "users"])?;
        json(req.query(query)).await
    }

    /// Look up one user by ID.
    pub async fn get_user(&self, id: &str) -> Result<User, Error> {
        self.user_request(id, Method::GET, "").await
    }

    /// Suspend a user's account access.
    pub async fn suspend_user(&self, id: &str) -> Result<User, Error> {
        self.user_request(id, Method::POST, ":suspend").await
    }

    /// Restore a suspended user's access.
    pub async fn reactivate_user(&self, id: &str) -> Result<User, Error> {
        self.user_request(id, Method::POST, ":reactivate").await
    }

    async fn user_request(&self, id: &str, method: Method, suffix: &str) -> Result<User, Error> {
        validate_id(id)?;
        let req = self.client().await?.endpoint(
            method,
            &["v1", "accounts", &self.account, "users"],
            &[&format!("{id}{suffix}")],
        )?;
        let user: User = json(req).await?;
        if user.id != id {
            return Err(Error::LookupMismatch);
        }
        Ok(user)
    }
}
