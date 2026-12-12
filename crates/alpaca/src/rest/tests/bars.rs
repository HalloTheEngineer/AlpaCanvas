use super::*;

#[tokio::test]
async fn bars_request_newest_first_and_return_chronologically() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buffer = vec![0u8; 8192];
        let read = socket.read(&mut buffer).await.unwrap();
        let request = String::from_utf8_lossy(&buffer[..read]).to_string();
        let body = r#"{"bars":[{"t":"2026-11-27T04:00:00Z","o":100,"h":101,"l":99,"c":100.5,"v":1},{"t":"2026-11-26T04:00:00Z","o":99,"h":100,"l":98,"c":99.5,"v":1}],"symbol":"SPY","next_page_token":null}"#;
        let response = format!(
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        socket.write_all(response.as_bytes()).await.unwrap();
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
    let bars = client
        .bars(
            &Symbol::new("SPY"),
            &BarsQuery::recent(Timeframe::Day1, 2, Feed::Iex),
        )
        .await
        .unwrap();
    let request = server.await.unwrap();

    assert!(request.contains("sort=desc"));
    assert_eq!(bars.len(), 2);
    assert!(bars[0].time < bars[1].time);
    assert_eq!(bars[1].time.format("%Y-%m-%d").to_string(), "2026-11-27");
}

#[tokio::test]
async fn multi_bars_are_grouped_and_chronological() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buffer = vec![0u8; 8192];
        let read = socket.read(&mut buffer).await.unwrap();
        let request = String::from_utf8_lossy(&buffer[..read]).to_string();
        let body = r#"{"bars":{"SPY":[{"t":"2026-11-27T04:00:00Z","o":100,"h":101,"l":99,"c":100.5,"v":1},{"t":"2026-11-26T04:00:00Z","o":99,"h":100,"l":98,"c":99.5,"v":1}],"QQQ":[{"t":"2026-11-27T04:00:00Z","o":400,"h":401,"l":399,"c":400.5,"v":2}]}}"#;
        let response = format!(
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        socket.write_all(response.as_bytes()).await.unwrap();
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
    let bars = client
        .bars_multi(
            &[Symbol::new("SPY"), Symbol::new("QQQ")],
            &BarsQuery::recent(Timeframe::Day1, 2, Feed::Iex),
        )
        .await
        .unwrap();
    let request = server.await.unwrap();

    assert!(request.contains("symbols=SPY"));
    assert!(request.contains("QQQ"));
    assert_eq!(bars["SPY"].len(), 2);
    assert!(bars["SPY"][0].time < bars["SPY"][1].time);
    assert_eq!(bars["QQQ"].len(), 1);
}

#[tokio::test]
async fn multi_bars_follows_next_page_token_per_symbol() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    // Alpaca applies limit per symbol, so a batched request answers with one
    // symbol per page plus a next_page_token. Dropping the token used to lose
    // every symbol after the first page.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let mut requests = Vec::new();
        for (body, token) in [
            (
                r#"{"bars":{"SPY":[{"t":"2026-11-27T04:00:00Z","o":100,"h":101,"l":99,"c":100.5,"v":1}]},"next_page_token":"page2"}"#,
                "page2",
            ),
            (
                r#"{"bars":{"QQQ":[{"t":"2026-11-27T04:00:00Z","o":400,"h":401,"l":399,"c":400.5,"v":2}],"SPY":[{"t":"2026-11-27T04:00:00Z","o":100,"h":101,"l":99,"c":100.5,"v":1}]},"next_page_token":null}"#,
                "SPY",
            ),
        ] {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buffer = vec![0u8; 8192];
            let read = socket.read(&mut buffer).await.unwrap();
            requests.push(String::from_utf8_lossy(&buffer[..read]).to_string());
            let response = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            socket.write_all(response.as_bytes()).await.unwrap();
            let _ = token;
        }
        requests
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
    let bars = client
        .bars_multi(
            &[Symbol::new("SPY"), Symbol::new("QQQ")],
            &BarsQuery::recent(Timeframe::Day1, 2, Feed::Iex),
        )
        .await
        .unwrap();
    let requests = server.await.unwrap();

    assert_eq!(requests.len(), 2, "one page per symbol");
    assert!(!requests[0].contains("page_token"), "{}", requests[0]);
    assert!(requests[1].contains("page_token=page2"), "{}", requests[1]);
    assert_eq!(bars["SPY"].len(), 1, "a repeated bar is not duplicated");
    assert_eq!(bars["QQQ"].len(), 1);
}
