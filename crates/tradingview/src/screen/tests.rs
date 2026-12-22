use super::*;
use alpa_domain::ScreenSort;

fn query() -> ScreenQuery {
    ScreenQuery {
        filters: vec![
            ScreenFilter {
                field: ScreenField::MarketCap,
                op: FilterOp::Greater,
                value: ScreenValue::Number(1e9),
            },
            ScreenFilter {
                field: ScreenField::Sector,
                op: FilterOp::Equals,
                value: ScreenValue::text("Finance"),
            },
        ],
        sort: ScreenSort {
            field: ScreenField::Pe,
            descending: false,
        },
        limit: 25,
        offset: 50,
    }
}

#[test]
fn request_restricts_exchanges_and_maps_filters() {
    let request = scanner_request(&query());
    assert_eq!(request["markets"], serde_json::json!(["america"]));
    assert_eq!(request["sort"]["sortBy"], "price_earnings_ttm");
    assert_eq!(request["sort"]["sortOrder"], "asc");
    assert_eq!(request["range"], serde_json::json!([50, 75]));
    let filters = request["filter"].as_array().unwrap();
    assert_eq!(filters.len(), 5);
    assert_eq!(filters[0]["left"], "exchange");
    assert_eq!(filters[0]["operation"], "in_range");
    assert_eq!(filters[0]["right"], serde_json::json!(EXCHANGES));
    assert_eq!(filters[1]["left"], "type");
    assert_eq!(filters[2]["left"], "typespecs");
    assert_eq!(filters[2]["operation"], "has_none_of");
    assert_eq!(filters[3]["left"], "market_cap_basic");
    assert_eq!(filters[3]["operation"], "greater");
    assert_eq!(filters[4]["left"], "sector");
    assert_eq!(filters[4]["operation"], "equal");
    assert_eq!(filters[4]["right"], "Finance");
}

#[test]
fn request_maps_technical_columns() {
    let query = ScreenQuery {
        filters: vec![ScreenFilter {
            field: ScreenField::RelativeVolume,
            op: FilterOp::Greater,
            value: ScreenValue::Number(1.5),
        }],
        sort: ScreenSort {
            field: ScreenField::Week52High,
            descending: true,
        },
        ..ScreenQuery::default()
    };
    let request = scanner_request(&query);
    assert_eq!(request["sort"]["sortBy"], "price_52_week_high");
    assert_eq!(request["sort"]["sortOrder"], "desc");
    let filters = request["filter"].as_array().unwrap();
    assert_eq!(filters[3]["left"], "relative_volume_10d_calc");
    assert_eq!(filters[3]["operation"], "greater");
    assert_eq!(filters[3]["right"], serde_json::json!(1.5));
    let columns = request["columns"].as_array().unwrap();
    assert!(columns.contains(&serde_json::json!("average_volume_10d_calc")));
    assert!(columns.contains(&serde_json::json!("price_52_week_high")));
}

#[test]
fn parses_rows_and_tolerates_nulls() {
    let value = serde_json::json!({
        "totalCount": 707,
        "data": [
            {
                "s": "NASDAQ:AAPL",
                "d": ["AAPL", "Apple Inc.", 345.87, -0.28, 34402399, 5026245593085.0, 38.5, null, "Electronic Technology", 44.2, 330.1, 300.4, 2.1, -0.02, 50000000, 0.69, 350.0, 250.0]
            },
            {
                "s": "NYSE:BRK.B",
                "d": ["BRK.B", null, "480.5", null, 1000, null, null, null, "Finance", null, null, null, null, null, null, null, null, null]
            }
        ]
    });
    let result = parse_result(&value).unwrap();
    assert_eq!(result.total, 707);
    assert_eq!(result.rows.len(), 2);
    assert_eq!(result.rows[0].symbol, "NASDAQ:AAPL");
    assert_eq!(result.rows[0].name, "Apple Inc.");
    assert_eq!(result.rows[0].price, Some(345.87));
    assert_eq!(result.rows[0].dividend_yield, None);
    assert_eq!(result.rows[0].rsi, Some(44.2));
    assert_eq!(result.rows[0].average_volume, Some(50_000_000.0));
    assert_eq!(result.rows[0].relative_volume, Some(0.69));
    assert_eq!(result.rows[0].week52_high, Some(350.0));
    assert_eq!(result.rows[0].week52_low, Some(250.0));
    assert_eq!(result.rows[1].price, Some(480.5));
    assert_eq!(result.rows[1].name, "");
    assert!(result.rows[1].chartable());
}

#[test]
fn skips_rows_without_a_symbol() {
    let value = serde_json::json!({
        "totalCount": 1,
        "data": [{ "d": ["X"] }, { "s": "", "d": [] }]
    });
    let result = parse_result(&value).unwrap();
    assert!(result.rows.is_empty());
}

#[tokio::test]
async fn scan_url_posts_and_parses() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buffer = vec![0u8; 16384];
        let read = socket.read(&mut buffer).await.unwrap();
        let request = String::from_utf8_lossy(&buffer[..read]).to_string();
        let body = r#"{"totalCount":1,"data":[{"s":"NASDAQ:MSFT","d":["MSFT","Microsoft",450,-3.6,28211559,3341787451172,23.5,0.7,"Technology Services",27,516,447,-15,-0.49,28000000,1.1,470,300]}]}"#;
        let response = format!(
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        socket.write_all(response.as_bytes()).await.unwrap();
        socket.flush().await.ok();
        request
    });
    let response = scan_url(&format!("http://{address}/scan"), &query())
        .await
        .unwrap();
    let request = server.await.unwrap();
    assert!(request.contains("POST /scan"), "{request}");
    assert!(request.contains("market_cap_basic"), "{request}");
    assert!(request.contains("average_volume_10d_calc"), "{request}");
    assert_eq!(response.status, 200);
    assert_eq!(response.result.total, 1);
    assert_eq!(response.result.rows[0].symbol, "NASDAQ:MSFT");
    assert_eq!(response.result.rows[0].pe, Some(23.5));
}

#[tokio::test]
async fn scan_url_reports_http_errors() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buffer = vec![0u8; 8192];
        let _ = socket.read(&mut buffer).await.unwrap();
        let body = "rate limited";
        let response = format!(
            "HTTP/1.1 429 Too Many Requests\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        socket.write_all(response.as_bytes()).await.unwrap();
        socket.flush().await.ok();
    });
    let error = scan_url(&format!("http://{address}/scan"), &query())
        .await
        .unwrap_err();
    server.await.unwrap();
    assert!(error.to_string().contains("429"), "{error}");
}

#[test]
fn fundamentals_request_filters_by_symbol() {
    let symbols = vec!["AAPL".to_string(), "BRK.B".to_string()];
    let request = fundamentals_request(&symbols);
    assert_eq!(request["markets"], serde_json::json!(["america"]));
    assert_eq!(request["range"], serde_json::json!([0, 2]));
    let filters = request["filter"].as_array().unwrap();
    assert_eq!(filters.len(), 2);
    assert_eq!(filters[0]["left"], "name");
    assert_eq!(filters[0]["operation"], "in_range");
    assert_eq!(filters[0]["right"], serde_json::json!(symbols));
    assert_eq!(filters[1]["left"], "exchange");
    let columns = request["columns"].as_array().unwrap();
    assert_eq!(columns.len(), 5);
    assert!(columns.contains(&serde_json::json!("market_cap_basic")));
    assert!(!columns.contains(&serde_json::json!("close")));
}

#[test]
fn parses_fundamentals_by_plain_symbol() {
    let value = serde_json::json!({
        "data": [
            { "s": "NASDAQ:AAPL", "d": ["Apple Inc.", 5026245593085.0, 38.5, 0.44, "Electronic Technology"] },
            { "s": "NYSE:BRK.B", "d": [null, null, null, null, "Finance"] },
            { "s": "NYSE:NONE", "d": [null, null, null, null, null] },
            { "d": ["No symbol", 1, 2, 3, "Finance"] }
        ]
    });
    let map = parse_fundamentals(&value);
    assert_eq!(map.len(), 2);
    let aapl = &map["AAPL"];
    assert_eq!(aapl.name.as_deref(), Some("Apple Inc."));
    assert_eq!(aapl.market_cap, Some(5_026_245_593_085.0));
    assert_eq!(aapl.pe, Some(38.5));
    assert_eq!(aapl.dividend_yield, Some(0.44));
    assert_eq!(aapl.sector.as_deref(), Some("Electronic Technology"));
    let brk = &map["BRK.B"];
    assert_eq!(brk.name, None);
    assert_eq!(brk.sector.as_deref(), Some("Finance"));
    assert!(!map.contains_key("NONE"));
}

#[tokio::test]
async fn fundamentals_for_url_chunks_and_merges() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let mut requests = Vec::new();
        for _ in 0..2 {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buffer = vec![0u8; 65536];
            let read = socket.read(&mut buffer).await.unwrap();
            requests.push(String::from_utf8_lossy(&buffer[..read]).to_string());
            let symbol = if requests.len() == 1 {
                "NASDAQ:AAA"
            } else {
                "NYSE:BBB"
            };
            let body = format!(r#"{{"data":[{{"s":"{symbol}","d":["Co",1000,10,1,"Finance"]}}]}}"#);
            let response = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            socket.write_all(response.as_bytes()).await.unwrap();
            socket.flush().await.ok();
        }
        requests
    });
    let mut symbols = (0..FUNDAMENTALS_CHUNK)
        .map(|index| format!("S{index}"))
        .collect::<Vec<_>>();
    symbols.push("BBB".to_string());
    let map = fundamentals_for_url(&format!("http://{address}/scan"), &symbols)
        .await
        .unwrap();
    let requests = server.await.unwrap();
    assert_eq!(requests.len(), 2);
    assert!(requests[0].contains("POST /scan"), "{}", requests[0]);
    assert!(requests[0].contains("\"range\":[0,100]"), "{}", requests[0]);
    assert!(requests[1].contains("BBB"), "{}", requests[1]);
    assert_eq!(map.len(), 2);
    assert_eq!(map["AAA"].market_cap, Some(1000.0));
    assert_eq!(map["BBB"].sector.as_deref(), Some("Finance"));
}

#[test]
fn metric_request_uses_exact_global_tickers() {
    let tickers = vec!["NASDAQ:AAPL".to_string(), "CRYPTO:BTCUSD".to_string()];
    let request = metrics_request(&tickers);
    assert_eq!(request["markets"], serde_json::json!([]));
    assert_eq!(request["symbols"]["tickers"], serde_json::json!(tickers));
    assert_eq!(request["range"], serde_json::json!([0, 2]));
    let columns = request["columns"].as_array().unwrap();
    assert!(columns.contains(&serde_json::json!("MACD.signal")));
    assert!(columns.contains(&serde_json::json!("Perf.Y")));
    assert!(columns.contains(&serde_json::json!("relative_volume_10d_calc")));
}

#[test]
fn parses_watchlist_metrics_and_derives_macd_histogram() {
    let value = serde_json::json!({
        "data": [{
            "s": "NASDAQ:AAPL",
            "d": ["AAPL", "Apple", 200.0, 1.5, 1000.0, 3e12, 55.0, 190.0, 180.0, 2.5, 1.25, 800.0, 1.25, 4.0, 8.0, 12.0, 20.0]
        }]
    });
    let rows = parse_metrics(&value);
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row.market_cap, Some(3e12));
    assert_eq!(row.rsi, Some(55.0));
    assert_eq!(row.sma50, Some(190.0));
    assert_eq!(row.sma200, Some(180.0));
    assert_eq!(row.macd, Some(2.5));
    assert_eq!(row.macd_histogram, Some(1.25));
    assert_eq!(row.average_volume, Some(800.0));
    assert_eq!(row.relative_volume, Some(1.25));
    assert_eq!(row.return_1m, Some(4.0));
    assert_eq!(row.return_3m, Some(8.0));
    assert_eq!(row.return_6m, Some(12.0));
    assert_eq!(row.return_1y, Some(20.0));
}

#[tokio::test]
async fn metrics_for_url_preserves_requested_symbol_names() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buffer = vec![0u8; 32768];
        let read = socket.read(&mut buffer).await.unwrap();
        let request = String::from_utf8_lossy(&buffer[..read]).to_string();
        let body = r#"{"totalCount":2,"data":[{"s":"NASDAQ:AAPL","d":["AAPL","Apple",200,1,1000,3000,50,190,180,2,1,800,1.2,3,6,9,12]},{"s":"CRYPTO:BTCUSD","d":["BTCUSD","Bitcoin",60000,2,100,1000000,60,59000,58000,20,10,90,1.1,4,8,10,20]}]}"#;
        let response = format!(
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        socket.write_all(response.as_bytes()).await.unwrap();
        socket.flush().await.ok();
        request
    });
    let response = metrics_for_url(
        &format!("http://{address}/scan"),
        &["NASDAQ:AAPL".to_string(), "BTC/USD".to_string()],
    )
    .await
    .unwrap();
    let request = server.await.unwrap();
    assert!(request.contains("NASDAQ:AAPL"), "{request}");
    assert!(request.contains("CRYPTO:BTCUSD"), "{request}");
    assert_eq!(response.result.total, 2);
    assert_eq!(response.result.rows[0].symbol, "NASDAQ:AAPL");
    assert_eq!(response.result.rows[1].symbol, "BTC/USD");
    assert_eq!(response.result.rows[0].macd_histogram, Some(1.0));
}

#[tokio::test]
async fn fundamentals_for_skips_empty_symbol_lists() {
    let map = fundamentals_for(&[]).await.unwrap();
    assert!(map.is_empty());
    let map = fundamentals_for(&["BTC/USD".to_string()]).await.unwrap();
    assert!(map.is_empty());
}
