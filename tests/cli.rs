#![cfg(feature = "cli")]
use std::process::Command;

#[test]
fn cli_validates_arguments_before_credentials() {
    for (args, code) in [
        (vec!["--help"], 0),
        (vec![], 2),
        (vec!["vaults", "secret"], 2),
        (vec!["vaults"], 1),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_onepassword-sdk"))
            .env_remove("OP_CONNECT_HOST")
            .env_remove("OP_CONNECT_TOKEN")
            .args(args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(code));
        assert!(!String::from_utf8_lossy(&output.stderr).contains("secret"));
    }
}
