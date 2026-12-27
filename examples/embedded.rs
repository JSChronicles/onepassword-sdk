//! Read one service account reference without printing any secret.
use onepassword_sdk::{Error, OnePassword};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Error> {
    let sdk = OnePassword::from_env()?;
    let reference =
        std::env::var("OP_TEST_REFERENCE").map_err(|_| Error::Environment("OP_TEST_REFERENCE"))?;
    let secret = sdk.secrets()?.resolve(&reference).await?;
    sdk.account()?.release().await?;
    if secret.expose().is_empty() {
        return Err(Error::MissingValue);
    }
    println!("Resolved a nonempty secret.");
    Ok(())
}
