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
#[cfg(feature = "users")]
#[tokio::test]
async fn user_pages_and_actions() {
    use onepassword_sdk::{
        AdminClient,
        users::{UserFilter, UserQuery},
    };
    let (host, req) = mock_server("200 OK", br#"{"results":[],"next_page_token":"opaque"}"#);
    let page = AdminClient::new(&host, "acct", "private")
        .unwrap()
        .list_users(&UserQuery {
            filter: Some(UserFilter::Active),
            max_page_size: Some(2),
            page_token: Some("a+b"),
        })
        .await
        .unwrap();
    assert_eq!(page.next_page_token.as_deref(), Some("opaque"));
    let req = req.join().unwrap();
    assert_eq!(
        req.line,
        "GET /proxy/v1/accounts/acct/users?filter=user.isActive%28%29&max_page_size=2&page_token=a%2Bb HTTP/1.1"
    );
    assert!(req.headers.contains("authorization: Bearer private"));
    for (method, suffix) in [("GET", ""), ("POST", ":suspend"), ("POST", ":reactivate")] {
        let (host, req) = mock_server("200 OK", br#"{"id":"uid","email":"private"}"#);
        let client = AdminClient::new(&host, "acct", "token").unwrap();
        assert!(matches!(
            client.suspend_user("../x").await,
            Err(super::Error::InvalidId)
        ));
        let user = match suffix {
            ":suspend" => client.suspend_user("uid").await,
            ":reactivate" => client.reactivate_user("uid").await,
            _ => client.get_user("uid").await,
        }
        .unwrap();
        assert!(user.state.is_none());
        assert!(!format!("{user:?}").contains("private"));
        assert_eq!(
            req.join().unwrap().line,
            format!("{method} /proxy/v1/accounts/acct/users/uid{suffix} HTTP/1.1")
        );
    }
}
