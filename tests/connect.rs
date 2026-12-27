use onepassword_sdk::{Client, Error};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    thread::{self, JoinHandle},
    time::Duration,
};

#[cfg(any(feature = "oauth", feature = "partnership"))]
#[path = "connect/cloud.rs"]
mod cloud;

struct Request {
    line: String,
    headers: String,
    body: Vec<u8>,
}

fn server(status: &'static str, body: &'static [u8]) -> (Client, JoinHandle<Request>) {
    let (host, handle) = mock_server(status, body);
    (Client::new(&host, "test-token").unwrap(), handle)
}

fn mock_server(status: &'static str, body: &'static [u8]) -> (String, JoinHandle<Request>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let host = format!("http://{}/proxy/", listener.local_addr().unwrap());
    let handle = thread::spawn(move || respond(&listener, status, body));
    (host, handle)
}

fn respond(listener: &TcpListener, status: &str, body: &[u8]) -> Request {
    let (mut stream, _) = listener.accept().unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut reader = BufReader::new(&stream);
    let mut lines = reader.by_ref().lines().map(Result::unwrap);
    let line = lines.next().unwrap();
    let headers = lines
        .take_while(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    let len = headers
        .lines()
        .find_map(|line| line.strip_prefix("content-length: "))
        .unwrap_or("0")
        .parse()
        .unwrap();
    let mut payload = vec![0; len];
    reader.read_exact(&mut payload).unwrap();
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .unwrap();
    stream.write_all(body).unwrap();
    Request {
        line,
        headers,
        body: payload,
    }
}

#[tokio::test]
async fn invalid_configuration_and_path_segments_fail_locally() {
    for host in [
        "http://example.org",
        "https://user:pass@example.org",
        "file:///foo",
        "https://example.org/?key=abc",
    ] {
        assert!(matches!(
            Client::new(host, "token"),
            Err(Error::InvalidHost)
        ));
    }
    for token in ["", " ", "token\r\nfoo"] {
        assert!(matches!(
            Client::new("https://example.org", token),
            Err(Error::InvalidToken)
        ));
    }
    let client = Client::new("https://example.org", "secret").unwrap();
    for id in ["", "..", "a/b", "%2f", "a?b"] {
        assert!(matches!(client.get_vault(id).await, Err(Error::InvalidId)));
    }
}

#[tokio::test]
async fn vault_filter_auth_and_redaction() {
    let (client, request) = server(
        "200 OK",
        br#"[{"id":"v","name":"private","contentVersion":5}]"#,
    );
    assert!(!format!("{client:?}").contains("test-token"));
    let vaults = client.list_vaults(Some("A & B")).await.unwrap();
    assert_eq!(vaults[0].metadata["contentVersion"], 5);
    assert!(!format!("{vaults:?}").contains("private"));
    let request = request.join().unwrap();
    assert_eq!(
        request.line,
        "GET /proxy/v1/vaults?filter=name+eq+%22A+%26+B%22 HTTP/1.1"
    );
    assert!(request.headers.contains("authorization: Bearer test-token"));
    assert!(request.body.is_empty());
}

#[tokio::test]
async fn redirects_and_error_payloads_are_never_forwarded() {
    for status in [
        "401 Unauthorized",
        "302 Found\r\nLocation: /other",
        "200 OK",
    ] {
        let (client, request) = server(status, b"secret response");
        let error = client.get_vault("v").await.unwrap_err();
        request.join().unwrap();
        assert!(!format!("{error:?} {error}").contains("secret"));
        if status.starts_with("200") {
            assert!(matches!(error, Error::Decode));
        } else {
            assert!(
                matches!(error,Error::Http{status:code,..} if status.starts_with(code.as_str()))
            );
        }
    }
}

#[cfg(feature = "items")]
#[tokio::test]
async fn item_round_trip_preserves_fields_and_extensions() {
    use serde_json::{Value, json};
    let body = br#"{"id":"i","title":"private","category":"LOGIN","vault":{"id":"v"},"fields":[{"id":"p","type":"CONCEALED","value":"secret","custom":true}]}"#;
    let (client, request) = server("200 OK", body);
    let item = client.get_item("v", "i").await.unwrap();
    assert_eq!(
        request.join().unwrap().line,
        "GET /proxy/v1/vaults/v/items/i HTTP/1.1"
    );
    assert_eq!(item.fields[0].value.as_deref(), Some("secret"));
    assert!(!format!("{item:?} {:?}", item.fields).contains("secret"));
    for method in ["POST", "PUT", "PATCH"] {
        let (client, request) = server("200 OK", body);
        let original: Value = serde_json::from_slice(body).unwrap();
        let patch = [json!({"op":"replace","path":"/favorite","value":true})];
        let (suffix, expected) = match method {
            "POST" => {
                client.create_item("v", &original).await.unwrap();
                ("", original)
            }
            "PUT" => {
                client.update_item("v", &item).await.unwrap();
                ("/i", original)
            }
            _ => {
                client.patch_item("v", "i", &patch).await.unwrap();
                ("/i", json!(patch))
            }
        };
        let request = request.join().unwrap();
        assert_eq!(
            request.line,
            format!("{method} /proxy/v1/vaults/v/items{suffix} HTTP/1.1")
        );
        assert_eq!(
            serde_json::from_slice::<Value>(&request.body).unwrap(),
            expected
        );
    }
    let (client, request) = server("204 No Content", b"");
    client.delete_item("v", "i").await.unwrap();
    assert_eq!(
        request.join().unwrap().line,
        "DELETE /proxy/v1/vaults/v/items/i HTTP/1.1"
    );
}

#[cfg(feature = "files")]
#[tokio::test]
async fn file_download_is_binary() {
    let (client, request) = server("200 OK", b"\xff\0");
    assert_eq!(
        client.download_file("v", "i", "f").await.unwrap(),
        b"\xff\0"
    );
    assert_eq!(
        request.join().unwrap().line,
        "GET /proxy/v1/vaults/v/items/i/files/f/content HTTP/1.1"
    );
}

#[cfg(feature = "server")]
#[tokio::test]
async fn server_health_is_public_but_activity_is_authenticated() {
    let (client, request) = server("200 OK", br#"{"name":"Connect","version":"1"}"#);
    assert_eq!(client.health().await.unwrap().version, "1");
    let request = request.join().unwrap();
    assert_eq!(request.line, "GET /proxy/health HTTP/1.1");
    assert!(!request.headers.contains("authorization"));
    let (client, request) = server("200 OK", b"[]");
    assert!(client.activity(10, 20).await.unwrap().is_empty());
    let request = request.join().unwrap();
    assert_eq!(
        request.line,
        "GET /proxy/v1/activity?limit=10&offset=20 HTTP/1.1"
    );
    assert!(request.headers.contains("authorization: Bearer test-token"));
}

#[cfg(feature = "items")]
#[tokio::test]
async fn item_summaries_need_no_secret_fields() {
    let (client, request) = server(
        "200 OK",
        br#"[{"id":"i","category":"LOGIN","title":"Test"}]"#,
    );
    let items = client.list_items("v", Some("Test")).await.unwrap();
    assert!(items[0].fields.is_empty());
    assert_eq!(
        request.join().unwrap().line,
        "GET /proxy/v1/vaults/v/items?filter=title+eq+%22Test%22 HTTP/1.1"
    );
}

#[cfg(feature = "files")]
#[tokio::test]
async fn inline_files_are_opt_in() {
    let (client, request) = server("200 OK", br#"[{"id":"f","name":"a","size":1}]"#);
    let files = client.list_files("v", "i", false).await.unwrap();
    assert!(files[0].content.is_none());
    assert_eq!(
        request.join().unwrap().line,
        "GET /proxy/v1/vaults/v/items/i/files?inline_files=false HTTP/1.1"
    );
    let (client, request) = server(
        "200 OK",
        br#"{"id":"f","name":"a","size":1,"content":"YQ=="}"#,
    );
    let file = client.get_file("v", "i", "f", true).await.unwrap();
    assert_eq!(file.content.as_deref(), Some("YQ=="));
    assert!(!format!("{file:?}").contains("YQ=="));
    assert_eq!(
        request.join().unwrap().line,
        "GET /proxy/v1/vaults/v/items/i/files/f?inline_files=true HTTP/1.1"
    );
}

#[cfg(feature = "server")]
#[tokio::test]
async fn probes_omit_authorization_and_version_prefix() {
    let (client, request) = server("200 OK", b".");
    client.heartbeat().await.unwrap();
    let request = request.join().unwrap();
    assert_eq!(request.line, "GET /proxy/heartbeat HTTP/1.1");
    assert!(!request.headers.contains("authorization"));
    let (client, request) = server("200 OK", b"count 1\n");
    assert_eq!(client.metrics().await.unwrap(), "count 1\n");
    let request = request.join().unwrap();
    assert_eq!(request.line, "GET /proxy/metrics HTTP/1.1");
    assert!(!request.headers.contains("authorization"));
}

#[tokio::test]
async fn vault_lookup_rejects_missing_and_ambiguous_matches() {
    let (client, request) = server("200 OK", br#"[{"id":"a","name":"dev"}]"#);
    assert!(matches!(
        client.vaults().by_name("Dev").await,
        Err(Error::NotFound)
    ));
    request.join().unwrap();
    let (client, request) = server(
        "200 OK",
        br#"[{"id":"a","name":"Dev"},{"id":"b","name":"Dev"}]"#,
    );
    assert!(matches!(
        client.vaults().by_name("Dev").await,
        Err(Error::Ambiguous)
    ));
    request.join().unwrap();
}

#[cfg(feature = "items")]
#[tokio::test]
async fn scoped_lookup_fetches_one_full_login_and_reads_fields_locally() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let host = format!("http://{}", listener.local_addr().unwrap());
    let handle = thread::spawn(move || {
        let vault = respond(&listener, "200 OK", br#"[{"id":"v","name":"Dev"}]"#);
        let list = respond(
            &listener,
            "200 OK",
            br#"[{"id":"i","title":"DB","category":"LOGIN"}]"#,
        );
        let login = respond(
            &listener,
            "200 OK",
            br#"{"id":"i","title":"DB","category":"LOGIN","fields":[
            {"id":"username","type":"STRING","value":"user","label":"custom"},
            {"id":"p","purpose":"PASSWORD","type":"CONCEALED","value":"secret","label":"custom"}
        ]}"#,
        );
        [vault.line, list.line, login.line]
    });
    let config = onepassword_sdk::ClientConfig {
        timeout: Duration::from_secs(5),
        ..Default::default()
    };
    let client = config.bearer(&host, "test-token").unwrap();
    let vault = client.vaults().by_name("Dev").await.unwrap();
    let login = client.items(&vault.id).by_title("DB").await.unwrap();
    assert_eq!(login.username().unwrap(), "user");
    assert_eq!(login.password().unwrap(), "secret");
    assert_eq!(
        login.field("p").unwrap().kind,
        onepassword_sdk::FieldKind::Concealed
    );
    assert!(matches!(
        login.field_by_label("custom"),
        Err(Error::Ambiguous)
    ));
    assert_eq!(
        handle.join().unwrap(),
        [
            "GET /v1/vaults?filter=name+eq+%22Dev%22 HTTP/1.1",
            "GET /v1/vaults/v/items?filter=title+eq+%22DB%22 HTTP/1.1",
            "GET /v1/vaults/v/items/i HTTP/1.1",
        ]
    );
}

#[cfg(feature = "items")]
#[tokio::test]
async fn secret_reads_are_redacted_and_distinguish_absence() {
    let body = br#"{"id":"i","title":"DB","category":"LOGIN","fields":[
        {"id":"p","type":"CONCEALED","value":"private"},
        {"id":"empty","type":"STRING"}
    ]}"#;
    let (client, request) = server("200 OK", body);
    let token = client.read_secret("v", "i", "p").await.unwrap();
    assert!(!format!("{token:?}").contains("private"));
    assert_eq!(token.expose(), "private");
    assert_eq!(token.into_inner(), "private");
    assert_eq!(
        request.join().unwrap().line,
        "GET /proxy/v1/vaults/v/items/i HTTP/1.1"
    );
    for id in ["empty", "missing"] {
        let (client, request) = server("200 OK", body);
        let error = client.read_secret("v", "i", id).await.unwrap_err();
        assert!(matches!(
            (id, error),
            ("empty", Error::MissingValue) | ("missing", Error::NotFound)
        ));
        request.join().unwrap();
    }
}

#[cfg(feature = "items")]
#[tokio::test]
async fn scoped_writes_send_login_and_minimal_title_patch() {
    use serde_json::{Value, json};
    let body = br#"{"id":"i","title":"DB","category":"LOGIN"}"#;
    let (client, request) = server("200 OK", body);
    client
        .items("v")
        .create_login("DB", "user", "secret")
        .await
        .unwrap();
    let request = request.join().unwrap();
    assert_eq!(request.line, "POST /proxy/v1/vaults/v/items HTTP/1.1");
    let sent: Value = serde_json::from_slice(&request.body).unwrap();
    assert_eq!(sent["vault"]["id"], "v");
    assert_eq!(sent["fields"][0]["purpose"], "USERNAME");
    assert_eq!(sent["fields"][1]["type"], "CONCEALED");
    assert_eq!(sent["fields"][1]["value"], "secret");
    let (client, request) = server("200 OK", body);
    client.items("v").rename("i", "New").await.unwrap();
    let request = request.join().unwrap();
    assert_eq!(request.line, "PATCH /proxy/v1/vaults/v/items/i HTTP/1.1");
    assert_eq!(
        serde_json::from_slice::<Value>(&request.body).unwrap(),
        json!([{"op":"replace","path":"/title","value":"New"}])
    );
}

#[cfg(feature = "items")]
#[tokio::test]
async fn mismatched_resource_ids_never_return_secrets() {
    for body in [
        br#"{"id":"other","category":"LOGIN","title":"DB","fields":[{"id":"p","type":"STRING","value":"private"}]}"#.as_slice(),
        br#"{"id":"i","category":"LOGIN","title":"DB","vault":{"id":"other"},"fields":[{"id":"p","type":"STRING","value":"private"}]}"#,
    ] {
        let (client, request) = server("200 OK", body);
        assert!(matches!(client.read_secret("v","i","p").await,Err(Error::LookupMismatch)));
        request.join().unwrap();
    }
}

#[tokio::test]
async fn wrong_vault_is_rejected() {
    let (client, request) = server("200 OK", br#"{"id":"other","name":"private"}"#);
    assert!(matches!(
        client.vaults().get("v").await,
        Err(Error::LookupMismatch)
    ));
    request.join().unwrap();
}

#[cfg(feature = "items")]
#[tokio::test]
async fn renamed_item_does_not_satisfy_a_title_lookup() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let host = format!("http://{}", listener.local_addr().unwrap());
    let handle = thread::spawn(move || {
        respond(
            &listener,
            "200 OK",
            br#"[{"id":"i","title":"DB","category":"LOGIN"}]"#,
        );
        respond(
            &listener,
            "200 OK",
            br#"{"id":"i","title":"Changed","category":"LOGIN"}"#,
        );
    });
    let client = Client::new(&host, "test-token").unwrap();
    assert!(matches!(
        client.items("v").by_title("DB").await,
        Err(Error::LookupMismatch)
    ));
    handle.join().unwrap();
}

#[cfg(feature = "items")]
#[tokio::test]
async fn invalid_references_are_rejected_locally_and_redacted() {
    let client = Client::new("http://127.0.0.1:1", "test-token").unwrap();
    for reference in [
        "op://private",
        "op://private/i",
        "op://private//p",
        "op://private/i/ ",
        "op://private/i/p?attribute=otp",
        "op://private/i/p/extra/part",
        "https://private/i/p",
        "op://private/i/p%20x",
    ] {
        let error = client.resolve_secret(reference).await.unwrap_err();
        assert!(matches!(error, Error::InvalidReference));
        assert!(!format!("{error:?} {error}").contains("private"));
    }
}

#[cfg(feature = "items")]
#[tokio::test]
async fn references_match_by_name_id_and_section_without_guessing() {
    for (reference, expected) in [
        ("op://dev/Deploy/Prod/API key", Some("production")),
        ("OP://v/i/s2/f2", Some("test")),
        ("op://v/i/f2?attribute=id", Some("f2")),
        ("op://v/i/f2?attr=type", Some("CONCEALED")),
        ("op://v/i/f2?attr=value", Some("test")),
        ("op://DEV/deploy/f2", Some("test")),
        ("op://dev/deploy/api key", None),
    ] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let host = format!("http://{}", listener.local_addr().unwrap());
        let handle = thread::spawn(move || {
            let vaults = respond(&listener, "200 OK", br#"[{"id":"v","name":"Dev"}]"#);
            let items = respond(
                &listener,
                "200 OK",
                br#"[{"id":"i","title":"Deploy","category":"LOGIN"}]"#,
            );
            let full = respond(&listener,"200 OK",br#"{"id":"i","title":"Deploy","category":"LOGIN","vault":{"id":"v"},
               "sections":[{"id":"s1","label":"prod"},{"id":"s2","label":"testing"}],
               "fields":[
                 {"id":"f1","type":"CONCEALED","section":{"id":"s1"},"label":"API key","value":"production"},
                 {"id":"f2","type":"CONCEALED","section":{"id":"s2"},"label":"API key","value":"test"}
               ]}"#);
            [vaults.line, items.line, full.line]
        });
        let result = Client::new(&host, "test-token")
            .unwrap()
            .resolve_secret(reference)
            .await;
        match expected {
            Some(value) => assert_eq!(result.unwrap().expose(), value),
            None => assert!(matches!(result, Err(Error::Ambiguous))),
        }
        assert_eq!(
            handle.join().unwrap(),
            [
                "GET /v1/vaults HTTP/1.1",
                "GET /v1/vaults/v/items HTTP/1.1",
                "GET /v1/vaults/v/items/i HTTP/1.1"
            ]
        );
    }
}

#[cfg(feature = "items")]
#[tokio::test]
async fn reference_id_and_name_collision_is_ambiguous() {
    let (client, request) = server(
        "200 OK",
        br#"[{"id":"v","name":"Dev"},{"id":"other","name":"V"}]"#,
    );
    assert!(matches!(
        client.resolve_secret("op://v/i/p").await,
        Err(Error::Ambiguous)
    ));
    request.join().unwrap();
}
#[tokio::test]
async fn builder_configures_only_selected_apis() {
    use onepassword_sdk::OnePassword;
    assert!(matches!(
        OnePassword::builder().build(),
        Err(Error::Unconfigured(_))
    ));
    let (host, request) = mock_server("200 OK", b"[]");
    let sdk = OnePassword::builder()
        .connect(&host, "private")
        .timeout(Duration::from_secs(3))
        .build()
        .unwrap();
    assert!(!format!("{sdk:?}").contains("private"));
    sdk.connect().unwrap().vaults().list().await.unwrap();
    assert!(
        request
            .join()
            .unwrap()
            .headers
            .contains("authorization: Bearer private")
    );
    #[cfg(feature = "users")]
    assert!(matches!(sdk.admin(), Err(Error::Unconfigured(_))));
}
#[tokio::test]
async fn retry_get_and_preserve_rate_limit() {
    #[cfg(feature = "observability")]
    let before = onepassword_sdk::observability::snapshot();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let host = format!("http://{}", listener.local_addr().unwrap());
    let handle = thread::spawn(move || {
        let first = respond(&listener, "429 Too Many Requests\r\nRetry-After: 0", b"");
        let second = respond(&listener, "200 OK", b"[]");
        assert_eq!(first.line, second.line);
        respond(
            &listener,
            "429 Too Many Requests\r\nRetry-After: 60",
            b"private",
        );
    });
    let sdk = onepassword_sdk::OnePassword::builder()
        .connect(&host, "token")
        .max_retries(1)
        .build()
        .unwrap();
    let client = sdk.connect().unwrap();
    client.list_vaults(None).await.unwrap();
    let err = client.list_vaults(None).await.unwrap_err();
    assert_eq!(err.retry_after(), Some(Duration::from_secs(60)));
    assert_eq!(err.status().unwrap().as_u16(), 429);
    #[cfg(feature = "observability")]
    {
        let after = onepassword_sdk::observability::snapshot();
        assert!(after.attempts >= before.attempts + 3);
        assert!(after.retries > before.retries);
        assert!(after.failures >= before.failures + 2);
        assert!(after.rate_limits >= before.rate_limits + 2);
    }
    handle.join().unwrap();
}
#[cfg(feature = "items")]
#[tokio::test]
async fn never_replay_writes() {
    let (host, req) = mock_server("503 Unavailable", b"");
    let sdk = onepassword_sdk::OnePassword::builder()
        .connect(&host, "token")
        .max_retries(1)
        .build()
        .unwrap();
    let err = sdk
        .connect()
        .unwrap()
        .delete_item("v", "i")
        .await
        .unwrap_err();
    assert_eq!(err.status().unwrap().as_u16(), 503);
    req.join().unwrap();
}
#[cfg(feature = "items")]
#[tokio::test]
async fn batch_reuses_items_and_keeps_failures_in_order() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let host = format!("http://{}", listener.local_addr().unwrap());
    let handle = thread::spawn(move || {
        respond(&listener, "200 OK", br#"[{"id":"v","name":"Dev"}]"#);
        respond(
            &listener,
            "200 OK",
            br#"[{"id":"i","title":"Login","category":"LOGIN"}]"#,
        );
        respond(&listener,"200 OK",br#"{"id":"i","title":"Login","category":"LOGIN","fields":[{"id":"a","type":"STRING","value":"one"},{"id":"b","type":"CONCEALED","value":"two"}]}"#);
    });
    let client = Client::new(&host, "token").unwrap();
    let results = client
        .resolve_many([
            "op://Dev/Login/a",
            "invalid",
            "op://v/i/b",
            "op://Dev/Login/a",
            "op://v/i/c",
        ])
        .await;
    assert_eq!(results[0].as_ref().unwrap().expose(), "one");
    assert!(matches!(results[1], Err(Error::InvalidReference)));
    assert_eq!(results[2].as_ref().unwrap().expose(), "two");
    assert_eq!(results[3].as_ref().unwrap().expose(), "one");
    assert!(matches!(results[4], Err(Error::NotFound)));
    handle.join().unwrap();
}
#[cfg(feature = "files")]
#[tokio::test]
async fn stream_binary_content_with_backpressure() {
    let (client, req) = server("200 OK", b"\0private\xff");
    let stream = client.files("v", "i").stream("f").await.unwrap();
    assert!(!format!("{stream:?}").contains("private"));
    let mut output = Vec::new();
    assert_eq!(stream.copy_to(&mut output).await.unwrap(), 9);
    assert_eq!(output, b"\0private\xff");
    assert!(req.join().unwrap().line.contains("/files/f/content"));
    let (client, req) = server("200 OK", b"");
    let mut stream = client.stream_file("v", "i", "f").await.unwrap();
    assert!(stream.chunk().await.unwrap().is_none());
    req.join().unwrap();
}
#[cfg(feature = "items")]
#[tokio::test]
async fn typed_drafts_and_unknown_values_round_trip() {
    use onepassword_sdk::{Category, FieldKind, ItemFilter, NewItem};
    let (client,req)=server("200 OK",br#"{"id":"i","category":"FUTURE","title":"T","fields":[{"id":"a","type":"FUTURE_FIELD"}]}"#);
    let draft = NewItem::login("T", "user", "private").tag("test").field(
        "key",
        FieldKind::Concealed,
        "private",
    );
    assert!(!format!("{draft:?}").contains("private"));
    let item = client.items("v").create(&draft).await.unwrap();
    let value = serde_json::to_value(item).unwrap();
    assert_eq!(value["category"], "FUTURE");
    assert_eq!(value["fields"][0]["type"], "FUTURE_FIELD");
    let body: serde_json::Value = serde_json::from_slice(&req.join().unwrap().body).unwrap();
    assert_eq!(body["fields"][2]["type"], "CONCEALED");
    assert_eq!(body["tags"][0], "test");
    let (client,req)=server("200 OK",br#"[{"id":"a","category":"LOGIN","title":"T"},{"id":"b","category":"PASSWORD","title":"T"}]"#);
    let rows = client
        .items("v")
        .list_filtered(ItemFilter {
            title: Some("T"),
            category: Some(Category::Login),
        })
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id, "a");
    assert!(req.join().unwrap().line.contains("filter=title"));
}
#[test]
fn shared_clients_support_async_tasks() {
    fn shared<T: Send + Sync + Clone>() {}
    shared::<Client>();
    shared::<onepassword_sdk::OnePassword>();
    #[cfg(feature = "oauth")]
    shared::<onepassword_sdk::oauth::OAuthClient>();
    #[cfg(any(feature = "users", feature = "events"))]
    shared::<onepassword_sdk::AdminClient>();
    #[cfg(feature = "partnership")]
    shared::<onepassword_sdk::partnership::PartnershipClient>();
}

#[cfg(feature = "server")]
#[tokio::test]
async fn activity_stream_advances_by_actual_count() {
    use futures_util::StreamExt;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let host = format!("http://{}", listener.local_addr().unwrap());
    let handle = thread::spawn(move || {
        let first = respond(&listener, "200 OK", br#"[{"id":"a"}]"#);
        let last = respond(&listener, "200 OK", b"[]");
        assert!(first.line.contains("limit=2&offset=0"));
        assert!(last.line.contains("limit=2&offset=1"));
    });
    let client = Client::new(&host, "token").unwrap();
    let mut pages = std::pin::pin!(client.activity_pages(std::num::NonZeroU32::new(2).unwrap()));
    assert_eq!(pages.next().await.unwrap().unwrap().len(), 1);
    assert!(pages.next().await.is_none());
    handle.join().unwrap();
}

#[cfg(all(feature = "partnership", feature = "users"))]
#[tokio::test]
async fn credentials_stay_on_their_configured_hosts() {
    let (connect, a) = mock_server("200 OK", b"[]");
    let (admin, b) = mock_server("200 OK", br#"{"results":[]}"#);
    let (billing, c) = mock_server(
        "200 OK",
        br#"{"customer_account_uid":"uid","status":"entitled"}"#,
    );
    let sdk = onepassword_sdk::OnePassword::builder()
        .connect(&connect, "connect-token")
        .admin(&admin, "account", "admin-token")
        .billing(&billing, "partner-token")
        .build()
        .unwrap();
    sdk.connect().unwrap().list_vaults(None).await.unwrap();
    sdk.admin()
        .unwrap()
        .list_users(&Default::default())
        .await
        .unwrap();
    sdk.billing().unwrap().get("uid").await.unwrap();
    for (req, token) in [
        (a, "connect-token"),
        (b, "admin-token"),
        (c, "partner-token"),
    ] {
        let headers = req.join().unwrap().headers;
        assert_eq!(headers.matches("authorization:").count(), 1);
        assert!(headers.contains(&format!("authorization: Bearer {token}")));
    }
}
#[cfg(feature = "items")]
#[tokio::test]
async fn generated_password_sends_recipe_without_plaintext() {
    use onepassword_sdk::{CharacterSet, NewItem, PasswordRecipe};
    let (client, req) = server(
        "201 Created",
        br#"{"id":"i","title":"t","category":"LOGIN"}"#,
    );
    let draft = NewItem::generated_login(
        "t",
        "user",
        PasswordRecipe {
            length: std::num::NonZeroU16::new(24),
            character_sets: vec![
                CharacterSet::Letters,
                CharacterSet::Digits,
                CharacterSet::Symbols,
            ],
            exclude_characters: "O0".into(),
        },
    );
    client.items("v").create(&draft).await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&req.join().unwrap().body).unwrap();
    let pwd = &body["fields"][1];
    assert!(pwd.get("value").is_none());
    assert_eq!(pwd["generate"], true);
    assert_eq!(
        pwd["recipe"],
        serde_json::json!({"length":24,"characterSets":["LETTERS","DIGITS","SYMBOLS"],"excludeCharacters":"O0"})
    );
}
#[cfg(all(feature = "items", feature = "files"))]
#[tokio::test]
async fn attachment_references_use_verified_resource_ids() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let host = format!("http://{}", listener.local_addr().unwrap());
    let handle = thread::spawn(move || {
        for _ in 0..2 {
            respond(&listener, "200 OK", br#"[{"id":"v","name":"Dev"}]"#);
            respond(
                &listener,
                "200 OK",
                br#"[{"id":"i","title":"Login","category":"LOGIN"}]"#,
            );
            respond(&listener,"200 OK",br#"{"id":"i","title":"Login","category":"LOGIN","files":[{"id":"f","name":"key.bin","size":2,"content_path":"https://invalid.example"}]}"#);
        }
        respond(&listener, "200 OK", b"\0\xff")
    });
    let client = Client::new(&host, "token").unwrap();
    assert_eq!(
        client
            .resolve_secret("op://Dev/Login/key.bin?attr=size")
            .await
            .unwrap()
            .expose(),
        "2"
    );
    let mut out = Vec::new();
    client
        .resolve_attachment("op://v/i/key.bin?attribute=content")
        .await
        .unwrap()
        .copy_to(&mut out)
        .await
        .unwrap();
    assert_eq!(out, b"\0\xff");
    assert_eq!(
        handle.join().unwrap().line,
        "GET /v1/vaults/v/items/i/files/f/content HTTP/1.1"
    );
}
#[cfg(feature = "items")]
#[tokio::test]
async fn secret_supports_explicit_and_drop_zeroization() {
    use zeroize::Zeroize;
    fn wipes_on_drop<T: zeroize::ZeroizeOnDrop>() {}
    wipes_on_drop::<onepassword_sdk::Secret>();
    let (client,req)=server("200 OK",br#"{"id":"i","category":"LOGIN","title":"t","fields":[{"id":"a","type":"STRING","value":"secret"}]}"#);
    let mut secret = client.read_secret("v", "i", "a").await.unwrap();
    secret.zeroize();
    assert!(secret.expose().is_empty());
    req.join().unwrap();
}
#[tokio::test]
async fn diagnostics_discard_server_text_and_limit_response_size() {
    let (client, req) = server(
        "403 Forbidden\r\nX-Request-ID: trace_123",
        br#"{"code":"permission_denied","message":"private"}"#,
    );
    let err = client.list_vaults(None).await.unwrap_err();
    assert_eq!(err.request_id(), Some("trace_123"));
    assert_eq!(
        err.api_code(),
        Some(onepassword_sdk::ApiCode::PermissionDenied)
    );
    assert!(!format!("{err:?} {err}").contains("private"));
    assert!(!format!("{err:?} {err}").contains("trace_123"));
    req.join().unwrap();
    for body in [br#"{"error":"private"}"#.as_slice(), &[b'x'; 9000]] {
        let (client, req) = server("400 Bad Request\r\nRequest-ID: unsafe value", body);
        let error = client.list_vaults(None).await.unwrap_err();
        assert!(error.api_code().is_none() && error.request_id().is_none());
        assert_eq!(error.status().unwrap().as_u16(), 400);
        req.join().unwrap();
    }
}
#[cfg(feature = "items")]
#[tokio::test]
async fn named_config_is_atomic_and_redacted() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let host = format!("http://{}", listener.local_addr().unwrap());
    let handle = thread::spawn(move || {
        respond(&listener, "200 OK", br#"[{"id":"v","name":"Dev"}]"#);
        respond(
            &listener,
            "200 OK",
            br#"[{"id":"i","title":"Login","category":"LOGIN"}]"#,
        );
        respond(&listener,"200 OK",br#"{"id":"i","title":"Login","category":"LOGIN","fields":[{"id":"a","type":"STRING","value":"private"}]}"#);
    });
    let sdk = onepassword_sdk::OnePassword::builder()
        .connect(&host, "token")
        .build()
        .unwrap();
    let resolver = sdk.secrets().unwrap();
    for key in ["", "1KEY", "a=b", "key"] {
        assert!(matches!(
            resolver
                .resolve_config([("KEY", "invalid"), (key, "invalid")])
                .await,
            Err(Error::InvalidConfig)
        ));
    }
    let config = resolver
        .resolve_config([("APP_KEY", "op://v/i/a")])
        .await
        .unwrap();
    assert_eq!(config.get("APP_KEY").unwrap().expose(), "private");
    assert!(config.get("OTHER").is_err());
    assert!(!format!("{config:?}").contains("private"));
    #[cfg(feature = "injection")]
    {
        let mut command = tokio::process::Command::new("test-only");
        command.env_clear();
        config.apply_to(&mut command);
        let (key, value) = command.as_std().get_envs().next().unwrap();
        assert_eq!(key, "APP_KEY");
        assert_eq!(value.unwrap(), "private");
    }
    handle.join().unwrap();
}
#[cfg(feature = "items")]
#[tokio::test]
async fn validation_reports_all_failures_without_values_or_references() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let host = format!("http://{}", listener.local_addr().unwrap());
    let handle = thread::spawn(move || {
        respond(&listener, "200 OK", br#"[{"id":"v","name":"Dev"}]"#);
        respond(
            &listener,
            "200 OK",
            br#"[{"id":"i","title":"Login","category":"LOGIN"}]"#,
        );
        respond(&listener,"200 OK",br#"{"id":"i","title":"Login","category":"LOGIN","fields":[{"id":"a","type":"STRING","value":"private"},{"id":"b","type":"STRING","value":""}]}"#);
    });
    let client = Client::new(&host, "token").unwrap();
    let errors = client
        .secrets()
        .validate(["op://v/i/a", "op://v/i/b", "private", "op://v/i/missing"])
        .await
        .unwrap_err();
    assert!(matches!(
        errors.failures(),
        [
            (1, Error::MissingValue),
            (2, Error::InvalidReference),
            (3, Error::NotFound)
        ]
    ));
    let msg = format!("{errors} {errors:?}");
    assert!(!msg.contains("private") && !msg.contains("op://"));
    handle.join().unwrap();
}
