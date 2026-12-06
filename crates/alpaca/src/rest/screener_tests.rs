//! REST screener endpoint tests.

use super::*;
use crate::auth::{AuthSource, Credentials, EnvSnapshot};
use crate::secrets::SecretString;

#[tokio::test]
async fn most_actives_request_passes_params_and_parses_symbols() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buffer = vec![0u8; 8192];
        let read = socket.read(&mut buffer).await.unwrap();
        let request = String::from_utf8_lossy(&buffer[..read]).to_string();
        let body = r#"{"last_updated":"2026-12-05T16:00:00Z","most_actives":[{"symbol":"AAPL","volume":100,"trade_count":5},{"symbol":"MSFT","volume":50,"trade_count":3}]}"#;
        let response = format!(
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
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
    let items = client.most_actives(MostActiveBy::Trades, 7).await.unwrap();
    let request = server.await.unwrap();
    assert!(
        request.contains("GET /v1beta1/screener/stocks/most-actives"),
        "{request}"
    );
    assert!(request.contains("by=trades"), "{request}");
    assert!(request.contains("top=7"), "{request}");
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].symbol, "AAPL");
    assert_eq!(items[1].trade_count, 3);
}

#[tokio::test]
async fn movers_request_passes_top_and_parses_gainers_and_losers() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buffer = vec![0u8; 8192];
        let read = socket.read(&mut buffer).await.unwrap();
        let request = String::from_utf8_lossy(&buffer[..read]).to_string();
        let body = r#"{"last_updated":"2026-12-05T16:00:00Z","gainers":[{"symbol":"AAPL","percent_change":5.2,"change":10.1,"price":200.3}],"losers":[{"symbol":"MSFT","percent_change":-4.1,"change":-20.2,"price":480.0}]}"#;
        let response = format!(
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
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
    let movers = client.movers(12).await.unwrap();
    let request = server.await.unwrap();
    assert!(
        request.contains("GET /v1beta1/screener/stocks/movers"),
        "{request}"
    );
    assert!(request.contains("top=12"), "{request}");
    assert_eq!(movers.gainers[0].symbol, "AAPL");
    assert_eq!(movers.gainers[0].percent_change, 5.2);
    assert_eq!(movers.losers[0].symbol, "MSFT");
    assert_eq!(movers.symbols().collect::<Vec<_>>(), vec!["AAPL", "MSFT"]);
}

#[tokio::test]
async fn most_actives_reports_entitlement_errors() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buffer = vec![0u8; 8192];
        let _ = socket.read(&mut buffer).await.unwrap();
        let body = r#"{"message":"subscription does not permit querying recent SIP data"}"#;
        let response = format!(
            "HTTP/1.1 403 Forbidden\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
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
    let error = client
        .most_actives(MostActiveBy::Volume, 5)
        .await
        .unwrap_err();
    server.await.unwrap();
    assert_eq!(error.status(), Some(403));
}
