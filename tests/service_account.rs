//! This test executable doubles as a fake op binary. No real account is used.
use onepassword_sdk::{Error, OnePassword};
use std::{env, io::Write, time::Duration};

fn fixture(args: &[&str]) {
    assert!(env::var("OP_SERVICE_ACCOUNT_TOKEN").is_ok_and(|v| v == "synthetic"));
    for key in [
        "OP_CONNECT_HOST",
        "OP_CONNECT_TOKEN",
        "OP_CLIENT_SECRET",
        "OP_SESSION_test",
    ] {
        assert!(env::var_os(key).is_none());
    }
    assert_eq!(env::var("OP_CACHE").unwrap(), "false");
    let output = match args {
        ["read", "--no-newline", "op://Test vault/Item/Key"] => "  private\n",
        ["read", "--no-newline", "op://v/i/f?attr=id"] => "identifier",
        ["read", "--no-newline", "op://v/i/slow"] => {
            std::thread::sleep(Duration::from_secs(10));
            "too late"
        }
        ["read", "--no-newline", "op://v/i/error"] => {
            eprintln!("private error");
            std::process::exit(7)
        }
        ["vault", "list", "--format=json"] => r#"[{"id":"v","name":"Test"}]"#,
        ["vault", "get", "v", "--format=json"] => r#"{"id":"v","name":"Test"}"#,
        ["item", "list", "--vault", "v", "--format=json"] => {
            r#"[{"id":"i","vault":{"id":"v"},"title":"Item","category":"LOGIN"}]"#
        }
        ["item", "get", "i", "--vault", "v", "--format=json"] => {
            r#"{"id":"i","vault":{"id":"v"},"title":"Item","category":"LOGIN","fields":[{"id":"password","type":"CONCEALED","value":"private"}]}"#
        }
        ["item", "get", "bad", "--vault", "v", "--format=json"] => {
            r#"{"id":"bad","vault":{"id":"other"},"title":"Item","category":"LOGIN"}"#
        }
        _ => std::process::exit(8),
    };
    std::io::stdout().write_all(output.as_bytes()).unwrap();
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let argv: Vec<_> = env::args().skip(1).collect();
    let args: Vec<_> = argv.iter().map(String::as_str).collect();
    match args.first().copied() {
        Some("read" | "vault" | "item") => fixture(&args),
        Some("check-env") => {
            let sdk = OnePassword::builder()
                .from_env()
                .unwrap()
                .op_path(env::current_exe().unwrap())
                .build()
                .unwrap();
            let secret = sdk
                .service_account()
                .unwrap()
                .resolve("op://Test vault/Item/Key")
                .await
                .unwrap();
            assert!(secret.expose() == "  private\n");
        }
        _ => exercise().await,
    }
}

async fn exercise() {
    let exe = env::current_exe().unwrap();
    let sdk = OnePassword::builder()
        .service_account("synthetic")
        .op_path(&exe)
        .build()
        .unwrap();
    let secrets = sdk.secrets().unwrap();
    let key = "op://Test vault/Item/Key";
    let config = secrets
        .resolve_config([("FIRST", key), ("SECOND", key)])
        .await
        .unwrap();
    for name in ["FIRST", "SECOND"] {
        assert!(config.get(name).unwrap().expose() == "  private\n");
    }
    secrets.validate([key, "op://v/i/f?attr=id"]).await.unwrap();
    let err = secrets.resolve("op://v/i/error").await.unwrap_err();
    assert!(matches!(err, Error::CliFailed(Some(7))));
    assert!(!format!("{err:?} {err}").contains("private"));
    let service = sdk.service_account().unwrap();
    assert_eq!(service.list_vaults().await.unwrap()[0].id, "v");
    assert_eq!(service.get_vault("v").await.unwrap().name, "Test");
    assert_eq!(service.list_items("v").await.unwrap()[0].id, "i");
    assert!(
        service
            .get_item("v", "i")
            .await
            .unwrap()
            .password()
            .unwrap()
            == "private"
    );
    assert!(matches!(
        service.get_item("v", "bad").await,
        Err(Error::LookupMismatch)
    ));
    let slow = OnePassword::builder()
        .service_account("synthetic")
        .op_path(&exe)
        .timeout(Duration::from_millis(150))
        .build()
        .unwrap();
    assert!(matches!(
        slow.secrets().unwrap().resolve("op://v/i/slow").await,
        Err(Error::Timeout)
    ));
    let status = tokio::process::Command::new(exe)
        .arg("check-env")
        .env("OP_SERVICE_ACCOUNT_TOKEN", "synthetic")
        .env("OP_CONNECT_HOST", "https://example.invalid")
        .env("OP_CONNECT_TOKEN", "unused")
        .env("OP_SESSION_test", "unused")
        .env("OP_CLIENT_SECRET", "unused")
        .env("OP_CLIENT_ID", "test")
        .env("OP_API_HOST", "https://example.invalid")
        .env("OP_ACCOUNT_ID", "acct")
        .env_remove("OP_ACCESS_TOKEN")
        .env_remove("OP_BILLING_HOST")
        .env_remove("OP_PARTNER_TOKEN")
        .status()
        .await
        .unwrap();
    assert!(status.success());
}
