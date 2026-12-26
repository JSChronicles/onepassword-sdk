//! Build an authenticated request for another service without sending it.
use onepassword_sdk::{Client, Error};

async fn status_request(
    connect: &Client,
    service: &reqwest::Client,
    vault: &str,
    item: &str,
    field: &str,
) -> Result<reqwest::RequestBuilder, Error> {
    let token = connect.read_secret(vault, item, field).await?;
    Ok(service
        .get("https://api.example.org/status")
        .bearer_auth(token.expose()))
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let connect = Client::from_env()?;
    let service = reqwest::Client::new();
    let _request = status_request(
        &connect,
        &service,
        &std::env::var("OP_VAULT_ID")?,
        &std::env::var("OP_ITEM_ID")?,
        &std::env::var("OP_FIELD_ID")?,
    )
    .await?
    .build()?;
    println!("Request prepared. No downstream request was sent.");
    Ok(())
}
