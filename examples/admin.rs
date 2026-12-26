//! Read first-page counts without printing user data, event details or credentials.
use onepassword_sdk::{AdminClient, events::EventQuery, oauth::OAuthClient, users::UserQuery};
use std::env;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let host = env::var("OP_API_HOST")?;
    let account = env::var("OP_ACCOUNT_ID")?;
    let oauth = OAuthClient::new(
        &host,
        &env::var("OP_CLIENT_ID")?,
        &env::var("OP_CLIENT_SECRET")?,
    )?;
    let token = oauth.token().await?;
    let client = AdminClient::new(&host, &account, &token.access_token)?;
    let users = client.list_users(&UserQuery::default()).await?;
    let events = client
        .audit_events(
            EventQuery::Window {
                start_time: None,
                end_time: None,
            },
            100,
        )
        .await?;
    println!(
        "First pages contain {} users and {} audit events.",
        users.results.len(),
        events.results.len()
    );
    Ok(())
}
