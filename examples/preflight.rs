//! Exercise the pinned core offline, without reading credentials.
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), onepassword_sdk::Error> {
    onepassword_sdk::embedded::preflight().await?;
    println!("Offline reference validation passed.");
    Ok(())
}
