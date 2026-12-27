//! Check one reference with the official CLI and an explicitly selected account.
use onepassword_sdk::{Error, OnePassword};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Error> {
    let sdk = OnePassword::from_env()?;
    let reference =
        std::env::var("OP_TEST_REFERENCE").map_err(|_| Error::Environment("OP_TEST_REFERENCE"))?;
    let value = sdk.service_account()?.resolve(&reference).await?;
    if value.expose().is_empty() {
        return Err(Error::MissingValue);
    }
    println!("Resolved a nonempty secret.");
    Ok(())
}
