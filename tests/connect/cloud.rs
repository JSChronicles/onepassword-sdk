use super::mock_server;
use onepassword_sdk::oauth::OAuthClient;

#[tokio::test]
async fn oauth_uses_basic_auth_and_form_bodies() {
    let (host, request) = mock_server(
        "200 OK",
        br#"{"access_token":"private","token_type":"Bearer","expires_in":900}"#,
    );
    let client = OAuthClient::new(&host, "id", "secret").unwrap();
    let token = client.token().await.unwrap();
    assert_eq!(token.access_token, "private");
    assert!(!format!("{client:?}{token:?}").contains("private"));
    assert!(!format!("{client:?}").contains("secret"));
    let req = request.join().unwrap();
    assert_eq!(req.line, "POST /proxy/v1/oauth/token HTTP/1.1");
    assert!(req.headers.contains("authorization: Basic aWQ6c2VjcmV0"));
    assert!(req.headers.contains("application/x-www-form-urlencoded"));
    assert_eq!(req.body, b"grant_type=client_credentials");
    let (host, request) = mock_server("200 OK", br#"{"active":false}"#);
    assert!(
        !OAuthClient::new(&host, "id", "secret")
            .unwrap()
            .introspect("a+b&")
            .await
            .unwrap()
            .active
    );
    let req = request.join().unwrap();
    assert_eq!(req.line, "POST /proxy/v1/oauth/introspect HTTP/1.1");
    assert_eq!(req.body, b"token=a%2Bb%26");
    let (host, request) = mock_server("200 OK", b"");
    OAuthClient::new(&host, "id", "secret")
        .unwrap()
        .revoke("private")
        .await
        .unwrap();
    let req = request.join().unwrap();
    assert_eq!(req.line, "POST /proxy/v1/oauth/revoke HTTP/1.1");
    assert_eq!(req.body, b"token=private");
}
