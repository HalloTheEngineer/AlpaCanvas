use super::portfolio::portfolio_params;
use super::*;
use crate::auth::{AuthSource, Credentials, EnvSnapshot};
use crate::secrets::SecretString;
use alpa_domain::{
    Adjustment, EquityRange, Feed, IntradayReporting, PortfolioRange, Symbol, Timeframe,
};

fn auth() -> Auth {
    Auth::from_credentials(
        "test",
        false,
        Credentials::ApiKey {
            key: SecretString::new("PK"),
            secret: SecretString::new("SECRET"),
        },
        AuthSource::ProfileApiKey,
        &EnvSnapshot::default(),
    )
    .unwrap()
}

#[test]
fn recent_bars_query_has_a_padded_window() {
    let query = BarsQuery::recent(Timeframe::Day1, 260, Feed::Iex);
    let start = query.start.expect("start");
    let end = query.end.expect("end");
    assert!(start < end);
    assert!((end - start).num_days() >= 400);
    assert_eq!(query.limit, 260);
    assert_eq!(query.adjustment, Adjustment::All);
}

#[test]
fn short_timeframes_still_get_a_multi_day_window() {
    let query = BarsQuery::recent(Timeframe::Min1, 300, Feed::Iex);
    let start = query.start.expect("start");
    let end = query.end.expect("end");
    assert!((end - start).num_days() >= 7);
}

#[test]
fn client_uses_configured_base_urls() {
    let client = AlpacaClient::new(auth()).unwrap();
    assert_eq!(
        client.auth().base_url.host_str(),
        Some("paper-api.alpaca.markets")
    );
    assert_eq!(
        client.auth().data_url.host_str(),
        Some("data.alpaca.markets")
    );
}

async fn capture_request(credentials: Credentials) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buffer = vec![0u8; 8192];
        let read = socket.read(&mut buffer).await.unwrap();
        let request = String::from_utf8_lossy(&buffer[..read]).to_string();

        let body = r#"{"id":"test-account"}"#;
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
        credentials,
        AuthSource::ProfileApiKey,
        &EnvSnapshot {
            base_url: Some(format!("http://{addr}")),
            ..Default::default()
        },
    )
    .unwrap();
    let client = AlpacaClient::new(auth).unwrap();
    client.account().await.unwrap();
    server.await.unwrap()
}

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

#[test]
fn portfolio_history_params_cover_presets_and_custom_days() {
    let preset = portfolio_params(
        EquityRange::preset(PortfolioRange::Month),
        "1H",
        IntradayReporting::MarketHours,
    );
    assert!(preset.contains(&("period", "1M".to_string())));
    assert!(preset.contains(&("timeframe", "1H".to_string())));
    assert!(preset.contains(&("cashflow_types", "JNLC,CSD,CSW".to_string())));
    assert!(preset.contains(&("intraday_reporting", "market_hours".to_string())));

    let start = chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
    let end = chrono::NaiveDate::from_ymd_opt(2026, 1, 31).unwrap();
    let custom = portfolio_params(
        EquityRange::Custom { start, end },
        "1D",
        IntradayReporting::ExtendedHours,
    );
    assert!(custom.contains(&("start", "2026-01-01T00:00:00Z".to_string())));
    assert!(custom.contains(&("end", "2026-01-31T23:59:59Z".to_string())));
    assert!(!custom.iter().any(|(key, _)| *key == "period"));
    assert!(!custom.iter().any(|(key, _)| *key == "intraday_reporting"));
}

#[tokio::test]
async fn assets_parse_and_request_active_equities() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buffer = vec![0u8; 8192];
        let read = socket.read(&mut buffer).await.unwrap();
        let request = String::from_utf8_lossy(&buffer[..read]).to_string();
        let body = r#"[{"symbol":"AAPL","name":"Apple Inc.","class":"us_equity","exchange":"NASDAQ","status":"active","tradable":true}]"#;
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
            base_url: Some(format!("http://{address}")),
            ..Default::default()
        },
    )
    .unwrap();
    let client = AlpacaClient::new(auth).unwrap();
    let assets = client.assets().await.unwrap();
    let request = server.await.unwrap();
    assert!(request.contains("GET /v2/assets"));
    assert!(request.contains("status=active"));
    assert!(request.contains("asset_class=us_equity"));
    assert_eq!(assets.len(), 1);
    assert_eq!(assets[0].symbol, "AAPL");
    assert_eq!(assets[0].name, "Apple Inc.");
}

#[tokio::test]
async fn portfolio_history_parses_equity_points() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buffer = vec![0u8; 8192];
        let read = socket.read(&mut buffer).await.unwrap();
        let request = String::from_utf8_lossy(&buffer[..read]).to_string();
        let body = r#"{"base_value":100000.0,"base_value_asof":"2026-11-20","equity":[100000.5,null,100250.25],"profit_loss":[0.5,null,250.25],"profit_loss_pct":[0.000005,null,0.0025],"timeframe":"1H","timestamp":[1763703000,1763706600,1763710200]}"#;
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
            base_url: Some(format!("http://{address}")),
            ..Default::default()
        },
    )
    .unwrap();
    let client = AlpacaClient::new(auth).unwrap();
    let history = client
        .portfolio_history(
            EquityRange::preset(PortfolioRange::Month),
            IntradayReporting::MarketHours,
        )
        .await
        .unwrap();
    let request = server.await.unwrap();

    assert!(request.contains("GET /v2/account/portfolio/history"));
    assert!(request.contains("period=1M"));
    assert!(request.contains("timeframe=1H"));
    assert_eq!(history.points.len(), 2);
    assert_eq!(
        history.points[0].equity,
        rust_decimal::Decimal::new(1000005, 1)
    );
    assert_eq!(
        history.points[1].equity,
        rust_decimal::Decimal::new(10025025, 2)
    );
    assert_eq!(history.base_value_asof.unwrap().to_string(), "2026-11-20");
    assert_eq!(history.timeframe, "1H");
    assert!(history.change().unwrap() > rust_decimal::Decimal::ZERO);
}

#[tokio::test]
async fn portfolio_history_custom_range_uses_dates_and_extended_hours() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buffer = vec![0u8; 8192];
        let read = socket.read(&mut buffer).await.unwrap();
        let request = String::from_utf8_lossy(&buffer[..read]).to_string();
        let body = r#"{"base_value":100.0,"equity":[100.0,101.0],"cashflow":{"CSD":[0.0,10.0]},"timeframe":"5Min","timestamp":[1767243600,1767243900]}"#;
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
            base_url: Some(format!("http://{address}")),
            ..Default::default()
        },
    )
    .unwrap();
    let client = AlpacaClient::new(auth).unwrap();
    let start = chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
    let end = chrono::NaiveDate::from_ymd_opt(2026, 1, 7).unwrap();
    let history = client
        .portfolio_history(
            EquityRange::Custom { start, end },
            IntradayReporting::ExtendedHours,
        )
        .await
        .unwrap();
    let request = server.await.unwrap();

    assert!(request.contains("timeframe=5Min"));
    assert!(request.contains("start=2026-01-01T05%3A00%3A00"));
    assert!(request.contains("end=2026-01-08T04%3A59%3A59"));
    assert!(request.contains("intraday_reporting=extended_hours"));
    assert!(request.contains("cashflow_types=JNLC%2CCSD%2CCSW"));
    assert!(!request.contains("period="));
    assert_eq!(history.points.len(), 2);
    assert_eq!(
        history.cashflows,
        vec![rust_decimal::Decimal::ZERO, rust_decimal::Decimal::from(10)]
    );
    assert_eq!(
        history.summary(true).change,
        Some(rust_decimal::Decimal::from(-9))
    );
}

#[tokio::test]
async fn portfolio_history_retries_with_daily_bars() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let mut requests = Vec::new();
        for attempt in 0..2 {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buffer = vec![0u8; 8192];
            let read = socket.read(&mut buffer).await.unwrap();
            requests.push(String::from_utf8_lossy(&buffer[..read]).to_string());
            let (status, body) = if attempt == 0 {
                (
                    "400 Bad Request",
                    r#"{"code":400,"message":"invalid timeframe provided: 1H"}"#.to_string(),
                )
            } else {
                (
                    "200 OK",
                    r#"{"base_value":100.0,"equity":[100.0,101.0],"profit_loss":[0.0,1.0],"profit_loss_pct":[0.0,0.01],"timeframe":"1D","timestamp":[1763703000,1763710200]}"#.to_string(),
                )
            };
            let response = format!(
                "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            socket.write_all(response.as_bytes()).await.unwrap();
            socket.flush().await.ok();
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
            base_url: Some(format!("http://{address}")),
            ..Default::default()
        },
    )
    .unwrap();
    let client = AlpacaClient::new(auth).unwrap();
    let history = client
        .portfolio_history(
            EquityRange::preset(PortfolioRange::Month),
            IntradayReporting::MarketHours,
        )
        .await
        .unwrap();
    let requests = server.await.unwrap();

    assert_eq!(requests.len(), 2);
    assert!(requests[0].contains("timeframe=1H"));
    assert!(requests[1].contains("timeframe=1D"));
    assert_eq!(history.timeframe, "1D");
    assert_eq!(history.points.len(), 2);
}

#[tokio::test]
async fn api_keys_use_apca_headers() {
    let request = capture_request(Credentials::ApiKey {
        key: SecretString::new("PK_TEST"),
        secret: SecretString::new("SECRET_TEST"),
    })
    .await;
    let lower = request.to_ascii_lowercase();
    assert!(request.starts_with("GET /v2/account "), "{request}");
    assert!(lower.contains("apca-api-key-id: pk_test"), "{request}");
    assert!(
        lower.contains("apca-api-secret-key: secret_test"),
        "{request}"
    );
    assert!(!lower.contains("authorization:"), "{request}");
}

#[tokio::test]
async fn oauth_uses_bearer_header() {
    let request = capture_request(Credentials::OAuth {
        token: SecretString::new("OAUTH_TOKEN"),
        scopes: None,
    })
    .await;
    let lower = request.to_ascii_lowercase();
    assert!(
        lower.contains("authorization: bearer oauth_token"),
        "{request}"
    );
    assert!(!lower.contains("apca-api-key-id"), "{request}");
}

#[tokio::test]
async fn crypto_bars_use_the_crypto_endpoint() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buffer = vec![0u8; 8192];
        let read = socket.read(&mut buffer).await.unwrap();
        let request = String::from_utf8_lossy(&buffer[..read]).to_string();
        let body = r#"{"bars":{"BTC/USD":[{"t":"2026-11-27T04:00:00Z","o":64000,"h":64500,"l":63800,"c":64200,"v":12},{"t":"2026-11-26T04:00:00Z","o":63000,"h":63500,"l":62800,"c":63200,"v":10}]},"next_page_token":null}"#;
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
    let bars = client
        .bars(
            &Symbol::new("BTC/USD"),
            &BarsQuery::recent(Timeframe::Day1, 2, Feed::Iex),
        )
        .await
        .unwrap();
    let request = server.await.unwrap();

    assert!(request.contains("/v1beta3/crypto/us/bars"), "{request}");
    assert!(request.contains("BTC%2FUSD"), "{request}");
    assert!(!request.contains("feed="), "{request}");
    assert!(!request.contains("adjustment="), "{request}");
    assert_eq!(bars.len(), 2);
    assert!(bars[0].time < bars[1].time);
    assert_eq!(bars[1].close.to_string(), "64200");
}

#[tokio::test]
async fn snapshots_fetch_each_market_once_and_parse_prices() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let mut requests = Vec::new();
        for _ in 0..2 {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buffer = vec![0u8; 8192];
            let read = socket.read(&mut buffer).await.unwrap();
            let request = String::from_utf8_lossy(&buffer[..read]).to_string();
            let body = if request.contains("/v2/stocks/snapshots") {
                r#"{"AAPL":{"latestTrade":{"p":191.25},"dailyBar":{"c":190.5},"prevDailyBar":{"c":180.0}}}"#
            } else {
                r#"{"BTC/USD":{"latestTrade":{"p":64000.5},"prevDailyBar":{"c":63000.0}}}"#
            };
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
            requests.push(request);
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
    let snapshots = client
        .snapshots(&[Symbol::new("AAPL"), Symbol::new("BTC/USD")], Feed::Iex)
        .await
        .unwrap();
    let requests = server.await.unwrap();

    assert_eq!(requests.len(), 2);
    assert!(requests[0].contains("/v2/stocks/snapshots"));
    assert!(requests[0].contains("symbols=AAPL"));
    assert!(requests[1].contains("/v1beta3/crypto/us/snapshots"));
    assert!(requests[1].contains("BTC%2FUSD"));
    assert_eq!(
        snapshots["AAPL"].price,
        Some(rust_decimal::Decimal::new(19125, 2))
    );
    assert_eq!(
        snapshots["AAPL"].prev_close,
        Some(rust_decimal::Decimal::from(180))
    );
    assert_eq!(
        snapshots["BTC/USD"].price,
        Some(rust_decimal::Decimal::new(640005, 1))
    );
    assert_eq!(
        snapshots["BTC/USD"].prev_close,
        Some(rust_decimal::Decimal::from(63000))
    );
}

#[tokio::test]
async fn assets_collect_equities_and_crypto() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let mut requests = Vec::new();
        for _ in 0..2 {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buffer = vec![0u8; 8192];
            let read = socket.read(&mut buffer).await.unwrap();
            let request = String::from_utf8_lossy(&buffer[..read]).to_string();
            let body = if request.contains("asset_class=us_equity") {
                r#"[{"symbol":"AAPL","name":"Apple Inc.","class":"us_equity","exchange":"NASDAQ","status":"active","tradable":true}]"#
            } else {
                r#"[{"symbol":"BTC/USD","name":"Bitcoin / US Dollar","class":"crypto","exchange":"CRYPTO","status":"active","tradable":true}]"#
            };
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
            requests.push(request);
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
            base_url: Some(format!("http://{address}")),
            ..Default::default()
        },
    )
    .unwrap();
    let client = AlpacaClient::new(auth).unwrap();
    let assets = client.assets().await.unwrap();
    let requests = server.await.unwrap();

    assert_eq!(requests.len(), 2);
    assert!(requests[0].contains("asset_class=us_equity"));
    assert!(requests[1].contains("asset_class=crypto"));
    assert_eq!(assets.len(), 2);
    assert!(assets
        .iter()
        .any(|asset| asset.symbol == "AAPL" && asset.asset_class == "us_equity"));
    assert!(assets
        .iter()
        .any(|asset| asset.symbol == "BTC/USD" && asset.asset_class == "crypto"));
}

#[tokio::test]
async fn network_monitor_captures_http_request_and_response() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buffer = vec![0u8; 8192];
        let _ = socket.read(&mut buffer).await.unwrap();
        let body = r#"{"id":"test-account"}"#;
        let response = format!(
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        socket.write_all(response.as_bytes()).await.unwrap();
    });

    let monitor = std::sync::Arc::new(crate::network::NetworkMonitor::new());
    let auth = Auth::from_credentials(
        "test",
        false,
        Credentials::ApiKey {
            key: SecretString::new("PK"),
            secret: SecretString::new("SECRET"),
        },
        AuthSource::ProfileApiKey,
        &EnvSnapshot {
            base_url: Some(format!("http://{address}")),
            ..Default::default()
        },
    )
    .unwrap();
    let client = AlpacaClient::with_network(auth, monitor.tap()).unwrap();
    client.account().await.unwrap();
    server.await.unwrap();

    let snapshot = monitor.snapshot();
    assert_eq!(snapshot.stats.http_requests, 1);
    assert_eq!(snapshot.events.len(), 2);
    assert!(snapshot.events.iter().any(|event| {
        event.kind == "response"
            && event.status == Some(200)
            && event
                .preview
                .as_deref()
                .is_some_and(|preview| preview.contains("test-account"))
    }));
    assert!(snapshot
        .events
        .iter()
        .all(|event| !event.detail().contains("SECRET")));
}

#[test]
fn backoff_honors_retry_after() {
    assert_eq!(
        backoff(0, Some(Duration::from_secs(2))),
        Duration::from_secs(2)
    );
    assert!(backoff(0, None) >= Duration::from_millis(500));
}
