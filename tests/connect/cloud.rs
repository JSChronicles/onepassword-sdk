use super::mock_server;
#[cfg(feature = "oauth")]
use onepassword_sdk::oauth::OAuthClient;

#[cfg(feature = "oauth")]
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
#[cfg(feature = "events")]
#[tokio::test]
async fn audit_events_resume_without_time_bounds() {
    use onepassword_sdk::{AdminClient, events::EventQuery};
    let (host,req)=mock_server("200 OK",br#"{"results":[{"id":"id","action":"report.view","insert_time":"2026-01-01T00:00:00Z","context":{"name":"private"}}],"next_page_token":"a+b"}"#);
    let page = AdminClient::new(&host, "acct", "token")
        .unwrap()
        .audit_events(
            EventQuery::Window {
                start_time: Some("2025-01-01T00:00:00Z"),
                end_time: None,
            },
            100,
        )
        .await
        .unwrap();
    assert_eq!(page.results[0].metadata["context"]["name"], "private");
    assert_eq!(
        req.join().unwrap().line,
        "GET /proxy/v3/accounts/acct/audit-events?max_page_size=100&start_time=2025-01-01T00%3A00%3A00Z HTTP/1.1"
    );
    let (host, req) = mock_server("200 OK", br#"{"results":[]}"#);
    let last = AdminClient::new(&host, "acct", "token")
        .unwrap()
        .audit_events(
            EventQuery::Continue(page.next_page_token.as_deref().unwrap()),
            100,
        )
        .await
        .unwrap();
    assert!(last.results.is_empty());
    assert_eq!(
        req.join().unwrap().line,
        "GET /proxy/v3/accounts/acct/audit-events?max_page_size=100&page_token=a%2Bb HTTP/1.1"
    );
}
#[cfg(feature = "partnership")]
#[tokio::test]
async fn billing_operations() {
    use onepassword_sdk::partnership::{NewAccount, PartnershipClient, Plan};
    let response =
        br#"{"customer_account_uid":"uid","activation_token":"private","status":"entitled"}"#;
    let (host, req) = mock_server("201 Created", response);
    let client = PartnershipClient::new(&host, "partner").unwrap();
    for invalid in ["../bad", "x_y", &"a".repeat(81)] {
        assert!(matches!(
            client.delete(invalid).await,
            Err(super::Error::InvalidId)
        ));
    }
    let result = client
        .create(&NewAccount {
            customer_account_uid: "uid",
            account_type: Plan::Family,
            domain: "b5test.eu",
            ends_at: None,
        })
        .await
        .unwrap();
    assert!(!format!("{result:?}").contains("private"));
    let req = req.join().unwrap();
    assert_eq!(req.line, "POST /proxy/api/v1/partners/accounts HTTP/1.1");
    assert!(req.headers.contains("authorization: Bearer partner"));
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&req.body).unwrap(),
        serde_json::json!({"customer_account_uid":"uid","account_type":"F","domain":"b5test.eu"})
    );
    let (host, req) = mock_server("200 OK", response);
    PartnershipClient::new(&host, "partner")
        .unwrap()
        .get("uid")
        .await
        .unwrap();
    assert_eq!(
        req.join().unwrap().line,
        "GET /proxy/api/v1/partners/accounts/uid HTTP/1.1"
    );
    let (host, req) = mock_server("200 OK", response);
    PartnershipClient::new(&host, "partner")
        .unwrap()
        .update_end_date("uid", "2030-01-01T00:00:00Z")
        .await
        .unwrap();
    let req = req.join().unwrap();
    assert_eq!(
        req.line,
        "PATCH /proxy/api/v1/partners/accounts/uid HTTP/1.1"
    );
    assert_eq!(req.body, br#"{"ends_at":"2030-01-01T00:00:00Z"}"#);
    let (host, req) = mock_server("204 No Content", b"");
    PartnershipClient::new(&host, "partner")
        .unwrap()
        .delete("uid")
        .await
        .unwrap();
    assert_eq!(
        req.join().unwrap().line,
        "DELETE /proxy/api/v1/partners/accounts/uid HTTP/1.1"
    );
}
#[cfg(feature = "users")]
#[tokio::test]
async fn managed_clients_share_and_renew_tokens() {
    let listener = super::TcpListener::bind("127.0.0.1:0").unwrap();
    let host = format!("http://{}", listener.local_addr().unwrap());
    let handle = super::thread::spawn(move || {
        for (token, count) in [("first", 2), ("second", 1)] {
            let body =
                format!(r#"{{"access_token":"{token}","expires_in":1,"token_type":"Bearer"}}"#);
            let r = super::respond(&listener, "200 OK", body.as_bytes());
            assert!(r.line.contains("/v1/oauth/token"));
            for _ in 0..count {
                let r = super::respond(&listener, "200 OK", br#"{"results":[]}"#);
                assert!(r.headers.contains(&format!("Bearer {token}")));
            }
        }
    });
    let sdk = onepassword_sdk::OnePassword::builder()
        .oauth(&host, "acct", "id", "secret")
        .build()
        .unwrap();
    let client = sdk.admin().unwrap();
    let other = client.clone();
    let query = Default::default();
    tokio::try_join!(client.list_users(&query), other.list_users(&query)).unwrap();
    tokio::time::sleep(super::Duration::from_secs(1)).await;
    client.list_users(&query).await.unwrap();
    handle.join().unwrap();
}
#[cfg(feature = "users")]
#[tokio::test]
async fn automatic_pages_keep_filters_and_reject_loops() {
    use futures_util::StreamExt;
    use onepassword_sdk::{
        AdminClient,
        users::{UserFilter, UserQuery},
    };
    let listener = super::TcpListener::bind("127.0.0.1:0").unwrap();
    let host = format!("http://{}", listener.local_addr().unwrap());
    let handle = super::thread::spawn(move || {
        for page in 0..2 {
            let req = super::respond(
                &listener,
                "200 OK",
                br#"{"results":[],"next_page_token":"opaque"}"#,
            );
            assert!(req.line.contains("filter=user.isActive"));
            assert_eq!(req.line.contains("page_token=opaque"), page == 1);
        }
    });
    let client = AdminClient::new(&host, "acct", "token").unwrap();
    let mut pages = std::pin::pin!(client.user_pages(UserQuery {
        filter: Some(UserFilter::Active),
        ..Default::default()
    }));
    for _ in 0..2 {
        pages.next().await.unwrap().unwrap();
    }
    assert!(matches!(
        pages.next().await,
        Some(Err(super::Error::PaginationLoop))
    ));
    handle.join().unwrap();
}
#[cfg(feature = "events")]
#[tokio::test]
async fn audit_stream_stops_on_empty_token() {
    use futures_util::StreamExt;
    use onepassword_sdk::{AdminClient, events::EventQuery};
    let (host, req) = mock_server("200 OK", br#"{"results":[],"next_page_token":""}"#);
    let client = AdminClient::new(&host, "acct", "token").unwrap();
    let mut stream = std::pin::pin!(client.audit_pages(EventQuery::Continue("cursor"), 100));
    stream.next().await.unwrap().unwrap();
    assert!(stream.next().await.is_none());
    assert!(req.join().unwrap().line.contains("page_token=cursor"));
}
