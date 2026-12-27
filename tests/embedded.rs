#![cfg(feature = "embedded")]
use onepassword_sdk::{Error, OnePassword, embedded};
#[tokio::test]
async fn explicit_selection_and_redaction() {
    let builder = OnePassword::builder()
        .service_account("ops_synthetic")
        .connect("https://localhost", "fixture");
    assert!(!format!("{builder:?}").contains("synthetic"));
    let sdk = match builder.build() {
        Err(Error::CoreUnavailable) => {
            assert!(matches!(
                embedded::preflight().await,
                Err(Error::CoreUnavailable)
            ));
            return;
        }
        other => other.unwrap(),
    };
    assert!(matches!(sdk.secrets(), Err(Error::AmbiguousBackend)));
    let account = sdk.account().unwrap();
    assert!(!format!("{sdk:?} {account:?}").contains("synthetic"));
    assert!(matches!(
        account.resolve("op://v/i/p").await,
        Err(Error::InvalidToken)
    ));
    assert!(
        embedded::validate_reference("op://v/i/section/p?attribute=totp")
            .await
            .is_ok()
    );
    assert!(matches!(
        embedded::validate_reference("broken").await,
        Err(Error::InvalidReference)
    ));
}

#[tokio::test]
async fn expired_before_initialization() {
    if matches!(embedded::preflight().await, Err(Error::CoreUnavailable)) {
        return;
    }
    let sdk = OnePassword::builder()
        .timeout(std::time::Duration::ZERO)
        .service_account("ops_synthetic")
        .build()
        .unwrap();
    let account = sdk.account().unwrap();
    assert!(matches!(account.initialize().await, Err(Error::Timeout)));
    account.release().await.unwrap();
}
