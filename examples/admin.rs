//! Read one page from each API with automatic OAuth renewal.
use onepassword_sdk::{AdminClient, Error, events::EventQuery, users::UserQuery};

fn required(name: &'static str) -> Result<String, Error> {
    std::env::var(name).map_err(|_| Error::Environment(name))
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Error> {
    let client = AdminClient::managed(
        &required("OP_API_HOST")?,
        &required("OP_ACCOUNT_ID")?,
        &required("OP_CLIENT_ID")?,
        &required("OP_CLIENT_SECRET")?,
    )?;
    let query = UserQuery::default();
    let (users, events) = tokio::try_join!(
        client.list_users(&query),
        client.audit_events(
            EventQuery::Window {
                start_time: None,
                end_time: None
            },
            100
        )
    )?;
    println!(
        "First pages contain {} users and {} audit events.",
        users.results.len(),
        events.results.len()
    );
    Ok(())
}
