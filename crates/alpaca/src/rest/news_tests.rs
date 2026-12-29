//! REST news endpoint tests.

use super::*;
use crate::auth::{AuthSource, Credentials, EnvSnapshot};
use crate::secrets::SecretString;
use alpa_domain::Symbol;

#[tokio::test]
async fn news_request_passes_symbols_and_parses_articles() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buffer = vec![0u8; 8192];
        let read = socket.read(&mut buffer).await.unwrap();
        let request = String::from_utf8_lossy(&buffer[..read]).to_string();
        let body = r#"{"news":[{"id":"n1","headline":"Apple news","summary":"Summary","author":"Wire","source":"benzinga","created_at":"2026-12-04T14:30:00Z","updated_at":"2026-12-04T14:30:00Z","url":"https://example.com/n1","symbols":["AAPL"],"images":[]}]}"#;
        let response = format!(
            "HTTP/1.1 200 OK
content-type: application/json
content-length: {}
connection: close

{}",
            body.len(),
            body
        );
        socket.write_all(response.as_bytes()).await.unwrap();
        socket.flush().await.ok();
        request
    });

    let auth = Auth::from_credentials(
        "test",
        false,
        Credentials::ApiKey {
            key: SecretString::new("PK"),
            secret: SecretString::new("SECRET"),
        },
        AuthSource::ProfileApiKey,
        &EnvSnapshot {
            data_url: Some(format!("http://{address}")),
            ..Default::default()
        },
    )
    .unwrap();
    let client = AlpacaClient::new(auth).unwrap();
    let articles = client.news(&[Symbol::from("AAPL")], 5).await.unwrap();
    let request = server.await.unwrap();
    assert!(request.contains("GET /v1beta1/news"), "{request}");
    assert!(request.contains("symbols=AAPL"), "{request}");
    assert!(request.contains("limit=5"), "{request}");
    assert_eq!(articles.len(), 1);
    assert_eq!(articles[0].headline, "Apple news");
    assert!(articles[0].matches_symbol("AAPL"));
}

#[tokio::test]
async fn a_numeric_article_id_does_not_drop_the_page() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buffer = vec![0u8; 8192];
        let _ = socket.read(&mut buffer).await.unwrap();
        // The live feed writes the id as a number.
        let body = r#"{"news":[{"id":151624254,"headline":"Apple news","summary":"Summary","author":"Wire","source":"benzinga","created_at":"2026-12-04T14:30:00Z","symbols":["AAPL"]}]}"#;
        let response = format!(
            "HTTP/1.1 200 OK
content-type: application/json
content-length: {}
connection: close

{}",
            body.len(),
            body
        );
        socket.write_all(response.as_bytes()).await.unwrap();
        socket.flush().await.ok();
    });

    let auth = Auth::from_credentials(
        "test",
        false,
        Credentials::ApiKey {
            key: SecretString::new("PK"),
            secret: SecretString::new("SECRET"),
        },
        AuthSource::ProfileApiKey,
        &EnvSnapshot {
            data_url: Some(format!("http://{address}")),
            ..Default::default()
        },
    )
    .unwrap();
    let client = AlpacaClient::new(auth).unwrap();
    let articles = client.news(&[Symbol::from("AAPL")], 5).await.unwrap();
    server.await.unwrap();
    assert_eq!(articles.len(), 1);
    assert_eq!(articles[0].headline, "Apple news");
}
