//! Opt-in, read-only smoke tests. Use dedicated test credentials.
use onepassword_sdk::{Client, Error};

#[cfg(any(feature = "users", feature = "events", feature = "partnership"))]
fn required(name: &'static str) -> Result<String, Error> {
    std::env::var(name).map_err(|_| Error::Environment(name))
}

#[tokio::test]
#[ignore = "requires a test Connect server and a scoped token"]
async fn connect_vaults() -> Result<(), Error> {
    let client = Client::from_env()?;
    let vaults = client.vaults().list().await?;
    if let Some(vault) = vaults.first() {
        client.vaults().get(&vault.id).await?;
    }
    Ok(())
}

#[cfg(any(feature = "users", feature = "events"))]
fn admin() -> Result<onepassword_sdk::AdminClient, Error> {
    onepassword_sdk::AdminClient::managed(
        &required("OP_API_HOST")?,
        &required("OP_ACCOUNT_ID")?,
        &required("OP_CLIENT_ID")?,
        &required("OP_CLIENT_SECRET")?,
    )
}

#[cfg(feature = "users")]
#[tokio::test]
#[ignore = "requires a test OAuth application with user read permission"]
async fn users() -> Result<(), Error> {
    let client = admin()?;
    let page = client
        .list_users(&onepassword_sdk::users::UserQuery {
            max_page_size: Some(1),
            ..Default::default()
        })
        .await?;
    if let Some(user) = page.results.first() {
        client.get_user(&user.id).await?;
    }
    Ok(())
}

#[cfg(feature = "events")]
#[tokio::test]
#[ignore = "requires a test OAuth application with audit read permission"]
async fn events() -> Result<(), Error> {
    use onepassword_sdk::events::EventQuery;
    admin()?
        .audit_events(
            EventQuery::Window {
                start_time: None,
                end_time: None,
            },
            1,
        )
        .await?;
    Ok(())
}

#[cfg(feature = "partnership")]
#[tokio::test]
#[ignore = "requires partner test credentials and an existing billing account"]
async fn billing() -> Result<(), Error> {
    onepassword_sdk::partnership::PartnershipClient::new(
        &required("OP_BILLING_HOST")?,
        &required("OP_PARTNER_TOKEN")?,
    )?
    .get(&required("OP_CUSTOMER_ACCOUNT_UID")?)
    .await?;
    Ok(())
}
