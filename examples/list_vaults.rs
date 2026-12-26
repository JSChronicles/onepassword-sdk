use onepassword_sdk::Client;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = Client::from_env()?;
    for vault in client.vaults().list().await? {
        println!("{}\t{}", vault.id, vault.name);
    }
    Ok(())
}
