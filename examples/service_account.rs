//! Check one reference with the official CLI and an explicitly selected account.
use onepassword_sdk::{Error, ServiceAccount};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Error> {
    let token = zeroize::Zeroizing::new(
        std::env::var("OP_SERVICE_ACCOUNT_TOKEN")
            .map_err(|_| Error::Environment("OP_SERVICE_ACCOUNT_TOKEN"))?,
    );
    let account = ServiceAccount::new(&token)?;
    let reference =
        std::env::var("OP_TEST_REFERENCE").map_err(|_| Error::Environment("OP_TEST_REFERENCE"))?;
    let value = account.resolve(&reference).await?;
    if value.expose().is_empty() {
        return Err(Error::MissingValue);
    }
    println!("Resolved a nonempty secret.");
    Ok(())
}
