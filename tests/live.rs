//! Opt-in, read-only smoke tests. Use dedicated test credentials.
use onepassword_sdk::{Client, Error};

#[cfg(any(feature = "oauth", feature = "partnership", feature = "items"))]
fn required(name: &'static str) -> Result<zeroize::Zeroizing<String>, Error> {
    std::env::var(name)
        .map(zeroize::Zeroizing::new)
        .map_err(|_| Error::Environment(name))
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
#[cfg(feature = "items")]
#[tokio::test]
#[ignore = "requires a test Connect field reference and its IDs"]
async fn connect_field() -> Result<(), Error> {
    let client = Client::from_env()?;
    let resolved = client
        .resolve_secret(&required("OP_TEST_REFERENCE")?)
        .await?;
    let direct = client
        .read_secret(
            &required("OP_VAULT_ID")?,
            &required("OP_ITEM_ID")?,
            &required("OP_FIELD_ID")?,
        )
        .await?;
    if direct.expose().is_empty() || direct.expose() != resolved.expose() {
        return Err(Error::LookupMismatch);
    }
    Ok(())
}

#[cfg(all(feature = "files", feature = "items"))]
#[tokio::test]
#[ignore = "requires a nonempty test attachment accessible through Connect"]
async fn connect_attachment() -> Result<(), Error> {
    let client = Client::from_env()?;
    let stream = client
        .resolve_attachment(&required("OP_TEST_ATTACHMENT")?)
        .await?;
    let count = stream.copy_to(&mut tokio::io::sink()).await?;
    if count == 0 {
        return Err(Error::MissingValue);
    }
    Ok(())
}

#[cfg(feature = "oauth")]
#[tokio::test]
#[ignore = "requires a test OAuth application"]
async fn oauth_token() -> Result<(), Error> {
    let client = onepassword_sdk::oauth::OAuthClient::new(
        &required("OP_API_HOST")?,
        &required("OP_CLIENT_ID")?,
        &required("OP_CLIENT_SECRET")?,
    )?;
    let token = client.token().await?;
    if !client.introspect(&token.access_token).await?.active {
        return Err(Error::InvalidToken);
    }
    Ok(())
}
#[cfg(feature = "service-account")]
#[tokio::test]
#[ignore = "requires the official op CLI and a test service account"]
async fn service_account() -> Result<(), Error> {
    let client = onepassword_sdk::ServiceAccount::new(&required("OP_SERVICE_ACCOUNT_TOKEN")?)?;
    if client
        .resolve(&required("OP_TEST_REFERENCE")?)
        .await?
        .expose()
        .is_empty()
    {
        return Err(Error::MissingValue);
    }
    client.list_vaults().await?;
    Ok(())
}

#[cfg(feature = "embedded")]
#[tokio::test]
#[ignore = "requires the verified core and a scoped test service account"]
async fn embedded_account() -> Result<(), Error> {
    let sdk = onepassword_sdk::OnePassword::builder()
        .service_account(&required("OP_SERVICE_ACCOUNT_TOKEN")?)
        .build()?;
    let reference = required("OP_TEST_REFERENCE")?;
    let secret = sdk.secrets()?.resolve(&reference).await?;
    if secret.expose().is_empty() {
        return Err(Error::MissingValue);
    }
    let account = sdk.account()?;
    let batch = account.resolve_many([reference.as_str()]).await;
    if batch.into_iter().next().ok_or(Error::Decode)??.expose() != secret.expose() {
        return Err(Error::LookupMismatch);
    }
    account.vaults().list(false).await?;
    account.release().await
}
