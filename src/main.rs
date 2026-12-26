use onepassword_sdk::Client;
use std::{env, process::ExitCode};

const USAGE: &str = "Usage: onepassword-sdk vaults\nSet OP_CONNECT_HOST and OP_CONNECT_TOKEN to list accessible vault names and IDs.";

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);
    let command = args.next();
    match (command.as_deref().and_then(|arg| arg.to_str()), args.next()) {
        (Some("-h" | "--help"), None) => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        (Some("vaults"), None) => {
            let result = match Client::from_env() {
                Ok(client) => client.vaults().list().await,
                Err(error) => Err(error),
            };
            match result {
                Ok(vaults) => {
                    for vault in vaults {
                        println!("{}\t{:?}", vault.id, vault.name);
                    }
                    ExitCode::SUCCESS
                }
                Err(error) => {
                    eprintln!("{error}");
                    ExitCode::FAILURE
                }
            }
        }
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}
