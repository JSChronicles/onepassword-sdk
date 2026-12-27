//! Events API v3 audit feed.
use super::{AdminClient, Error, Page, json};
use reqwest::Method;
use serde::Deserialize;
use std::fmt;

/// Audit record with extensible action-specific details.
#[derive(Deserialize)]
pub struct AuditEvent {
    /// Unique event ID.
    pub id: String,
    /// Action name from the event catalog.
    pub action: String,
    /// Time the event entered the feed.
    pub insert_time: String,
    /// Additional properties, including context and targets.
    #[serde(flatten)]
    pub metadata: serde_json::Map<String, serde_json::Value>,
}

/// Start a query by insertion time or resume from a previous response.
#[derive(Clone, Copy)]
pub enum EventQuery<'a> {
    /// Initial page. Both RFC 3339 bounds are exclusive.
    Window {
        /// Lower bound on insertion time.
        start_time: Option<&'a str>,
        /// Upper bound on insertion time.
        end_time: Option<&'a str>,
    },
    /// Nonempty opaque token from the preceding page.
    Continue(&'a str),
}
redacted_debug!(AuditEvent, EventQuery<'_>);

impl AdminClient {
    /// Stream audit pages, sending time bounds only on the first request.
    pub fn audit_pages<'a>(
        &'a self,
        query: EventQuery<'a>,
        size: u16,
    ) -> impl futures_util::Stream<Item = Result<Page<AuditEvent>, Error>> + 'a {
        let initial = match query {
            EventQuery::Window { .. } => None,
            EventQuery::Continue(token) => Some(token),
        };
        crate::pagination::pages(initial, move |token| async move {
            self.audit_events(
                token.as_deref().map(EventQuery::Continue).unwrap_or(query),
                size,
            )
            .await
        })
    }

    /// Fetch one page of audit events. Use 0 for the server default or up to 1000.
    pub async fn audit_events(
        &self,
        query: EventQuery<'_>,
        max_page_size: u16,
    ) -> Result<Page<AuditEvent>, Error> {
        let req = self
            .client()
            .await?
            .endpoint(
                Method::GET,
                &["v3", "accounts"],
                &[&self.account, "audit-events"],
            )?
            .query(&[("max_page_size", max_page_size)]);
        let req = match query {
            EventQuery::Window {
                start_time,
                end_time,
            } => req.query(&[("start_time", start_time), ("end_time", end_time)]),
            EventQuery::Continue(token) => req.query(&[("page_token", token)]),
        };
        json(req).await
    }
}
