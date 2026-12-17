use super::*;
use serde_json::json;
use std::collections::HashSet;

#[test]
fn index_table_is_valid() {
    assert_eq!(INDICES.len(), 61);
    let mut ids = HashSet::new();
    for index in &INDICES {
        assert!(!index.id.is_empty(), "{index:?}");
        assert!(!index.label.is_empty(), "{index:?}");
        assert!(index.symbolset.starts_with("SYML:"), "{index:?}");
        assert!(index.symbolset.contains(';'), "{index:?}");
        assert!(ids.insert(index.id), "duplicate id {}", index.id);
    }
    for region in HeatmapRegion::ALL {
        assert!(
            INDICES.iter().any(|index| index.region == region),
            "no indices for {}",
            region.label()
        );
    }
    assert_eq!(
        index_by_id("us-spx").map(|index| index.label),
        Some("S&P 500")
    );
    assert!(index_by_id("missing").is_none());
}

#[test]
fn index_request_uses_symbolset_and_global_markets() {
    let index = index_by_id("de-dax").unwrap();
    let request = index_request(index);
    assert_eq!(request["markets"], json!([]));
    assert_eq!(request["symbols"]["symbolset"], json!(["SYML:XETR;DAX"]));
    assert_eq!(request["symbols"]["tickers"], json!([]));
    assert_eq!(request["range"], json!([0, INDEX_LIMIT]));
    let columns = request["columns"].as_array().unwrap();
    for column in [
        "name",
        "description",
        "change",
        "market_cap_basic",
        "Perf.W",
        "Perf.YTD",
        "change|60",
        "Perf.3M",
        "Perf.Y",
        "premarket_change",
        "relative_volume_10d_calc",
        "Volatility.D",
        "gap",
    ] {
        assert!(columns.contains(&json!(column)), "missing {column}");
    }
}

#[test]
fn tickers_request_uses_explicit_tickers() {
    let tickers = vec!["NASDAQ:AAPL".to_string(), "XETR:SAP".to_string()];
    let request = tickers_request(&tickers);
    assert_eq!(request["markets"], json!([]));
    assert_eq!(request["symbols"]["tickers"], json!(tickers));
    assert_eq!(request["range"], json!([0, 2]));
}

#[test]
fn resolve_request_filters_instruments_and_names() {
    let tickers = vec!["AAPL".to_string(), "SAP".to_string()];
    let request = resolve_request(&tickers);
    let filters = request["filter"].as_array().unwrap();
    assert_eq!(filters[0]["left"], "name");
    assert_eq!(filters[0]["right"], json!(tickers));
    assert_eq!(filters[1]["left"], "type");
    assert_eq!(filters[1]["right"], json!(["stock", "dr", "fund", "etf"]));
    assert_eq!(request["range"], json!([0, 16]));
}

#[test]
fn parses_rows_and_performance_columns() {
    let value = json!({
        "totalCount": 2,
        "data": [
            {
                "s": "NASDAQ:AAPL",
                "d": ["AAPL", "Apple Inc.", 326.84, -0.25, 4749698141257.0,
                      "Electronic Technology", "NASDAQ", -7.5, -8.6, 19.8, true,
                      0.4, 1.1, 4.2, 9.3, 21.4, 0.15, -0.35, 1.62, 1.48, -0.12]
            },
            {
                "s": "XETR:SAP",
                "d": ["SAP", null, "179.08", "-2.4", null, null, null, null, null, null]
            }
        ]
    });
    let data = parse_heatmap(&value);
    assert_eq!(data.total, 2);
    assert_eq!(data.tiles.len(), 2);
    let aapl = &data.tiles[0];
    assert_eq!(aapl.symbol, "NASDAQ:AAPL");
    assert_eq!(aapl.ticker, "AAPL");
    assert_eq!(aapl.name, "Apple Inc.");
    assert_eq!(aapl.exchange, "NASDAQ");
    assert_eq!(aapl.change, Some(-0.25));
    assert_eq!(aapl.change_hour, Some(0.4));
    assert_eq!(aapl.change_4h, Some(1.1));
    assert_eq!(aapl.change_week, Some(-7.5));
    assert_eq!(aapl.change_month, Some(-8.6));
    assert_eq!(aapl.change_3m, Some(4.2));
    assert_eq!(aapl.change_6m, Some(9.3));
    assert_eq!(aapl.change_ytd, Some(19.8));
    assert_eq!(aapl.change_year, Some(21.4));
    assert_eq!(aapl.premarket_change, Some(0.15));
    assert_eq!(aapl.postmarket_change, Some(-0.35));
    assert_eq!(aapl.relative_volume, Some(1.62));
    assert_eq!(aapl.volatility_day, Some(1.48));
    assert_eq!(aapl.gap, Some(-0.12));
    assert_eq!(aapl.size, 4_749_698_141_257.0);
    let sap = &data.tiles[1];
    assert_eq!(sap.ticker, "SAP");
    assert_eq!(sap.exchange, "XETR");
    assert_eq!(sap.price, Some(179.08));
    assert!(sap.market_cap.is_none());
    assert_eq!(sap.size, 0.0);
}

#[test]
fn index_maps_keep_the_primary_share_class() {
    let value = json!({
        "totalCount": 5,
        "data": [
            {"s": "NASDAQ:GOOG", "d": ["GOOG", "Alphabet Inc.", 273.5, 4.4,
                3371727043281.0, "Technology Services", "NASDAQ", 0.0, 0.0, 0.0, false]},
            {"s": "NASDAQ:GOOGL", "d": ["GOOGL", "Alphabet Inc.", 277.7, 4.4,
                3370894436391.0, "Technology Services", "NASDAQ", 0.0, 0.0, 0.0, true]},
            {"s": "NASDAQ:FOXA", "d": ["FOXA", "Fox Corporation", 60.0, 1.0,
                37376719633.0, "Consumer Services", "NASDAQ", 0.0, 0.0, 0.0, false]},
            {"s": "NASDAQ:FOX", "d": ["FOX", "Fox Corporation", 58.0, 1.0,
                37308406538.0, "Consumer Services", "NASDAQ", 0.0, 0.0, 0.0, true]},
            {"s": "NYSE:BRK.B", "d": ["BRK.B", "Berkshire Hathaway Inc. New", 561.7, 0.5,
                1193713533731.0, "Finance", "NYSE", 0.0, 0.0, 0.0, false]}
        ]
    });
    let data = parse_index_heatmap(&value);
    let symbols = data
        .tiles
        .iter()
        .map(|tile| tile.symbol.as_str())
        .collect::<Vec<_>>();
    assert_eq!(symbols, vec!["NASDAQ:GOOGL", "NASDAQ:FOX", "NYSE:BRK.B"]);
    assert_eq!(data.total, 3);
    assert!(!data.truncated());

    // A custom map keeps every ticker the user asked for.
    assert_eq!(parse_heatmap(&value).tiles.len(), 5);
}

#[test]
fn index_maps_fall_back_to_the_largest_without_a_primary_flag() {
    let value = json!({
        "totalCount": 2,
        "data": [
            {"s": "XETR:AAA", "d": ["AAA", "Example AG", 10.0, 1.0, 100.0,
                "Technology Services", "XETR", 0.0, 0.0, 0.0]},
            {"s": "FRA:AAA", "d": ["AAA", "Example AG", 10.0, 1.0, 250.0,
                "Technology Services", "FRA", 0.0, 0.0, 0.0]}
        ]
    });
    let data = parse_index_heatmap(&value);
    assert_eq!(data.tiles.len(), 1);
    assert_eq!(data.tiles[0].symbol, "FRA:AAA");
    assert_eq!(data.total, 1);
}

#[test]
fn parse_defaults_totals_and_exchange() {
    let value = json!({
        "data": [{ "s": "TSE:7203", "d": ["7203"] }]
    });
    let data = parse_heatmap(&value);
    assert_eq!(data.total, 1);
    assert_eq!(data.tiles[0].exchange, "TSE");
    assert_eq!(data.tiles[0].ticker, "7203");
}

#[test]
fn resolves_plain_symbols_preferring_us_majors() {
    let value = json!({
        "data": [
            { "s": "XETR:SAP", "d": ["SAP", 200.0, "XETR"] },
            { "s": "NYSE:SAP", "d": ["SAP", 190.0, "NYSE"] },
            { "s": "TSE:7203", "d": ["7203", 250.0, "TSE"] },
            { "s": "NAG:7203", "d": ["7203", 240.0, "NAG"] },
            { "s": "NASDAQ:AAA", "d": ["AAA", 10.0, "NASDAQ"] },
            { "s": "NYSE:AAA", "d": ["AAA", 20.0, "NYSE"] },
            { "s": "OTC:ZZZ", "d": ["ZZZ", 5.0, "OTC"] },
            { "s": "OTC:ZZZ2", "d": ["ZZZ", 7.0, "OTC"] }
        ]
    });
    let requested = vec![
        "SAP".to_string(),
        "7203".to_string(),
        "AAA".to_string(),
        "ZZZ".to_string(),
        "MISS".to_string(),
    ];
    let map = resolve_plain(&value, &requested);
    assert_eq!(map["SAP"], "NYSE:SAP");
    assert_eq!(map["7203"], "TSE:7203");
    assert_eq!(map["AAA"], "NASDAQ:AAA");
    assert_eq!(map["ZZZ"], "OTC:ZZZ2");
    assert!(!map.contains_key("MISS"));
}

#[test]
fn requested_symbols_are_cleaned_and_deduplicated() {
    let symbols = vec![
        " aapl ".to_string(),
        "AAPL".to_string(),
        "XETR:SAP".to_string(),
        "bad symbol".to_string(),
        String::new(),
    ];
    assert_eq!(
        requested_symbols(&symbols),
        vec!["AAPL".to_string(), "XETR:SAP".to_string()]
    );
}

#[tokio::test]
async fn index_heatmap_url_posts_and_parses() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buffer = vec![0u8; 65536];
        let read = socket.read(&mut buffer).await.unwrap();
        let request = String::from_utf8_lossy(&buffer[..read]).to_string();
        let body = r#"{"totalCount":2,"data":[
            {"s":"NASDAQ:AAPL","d":["AAPL","Apple Inc.",326.8,-0.25,4749698141257,"Electronic Technology","NASDAQ",-7.5,-8.6,19.8]},
            {"s":"NASDAQ:MSFT","d":["MSFT","Microsoft",420.6,-0.38,3123977162268,"Technology Services","NASDAQ",-7.7,-11.0,-18.6]}
        ]}"#;
        let response = format!(
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        socket.write_all(response.as_bytes()).await.unwrap();
        socket.flush().await.ok();
        request
    });
    let index = index_by_id("us-ndx").unwrap();
    let response = index_heatmap_url(&format!("http://{address}/scan"), index)
        .await
        .unwrap();
    let request = server.await.unwrap();
    assert!(request.contains("POST /scan"), "{request}");
    assert!(request.contains("SYML:NASDAQ;NDX"), "{request}");
    assert_eq!(response.status, 200);
    assert_eq!(response.data.total, 2);
    assert_eq!(response.data.tiles.len(), 2);
}

#[tokio::test]
async fn symbols_heatmap_resolves_plain_and_fetches_qualified() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let mut requests = Vec::new();
        for step in 0..2 {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buffer = vec![0u8; 65536];
            let read = socket.read(&mut buffer).await.unwrap();
            let request = String::from_utf8_lossy(&buffer[..read]).to_string();
            requests.push(request);
            let body = if step == 0 {
                r#"{"data":[{"s":"NASDAQ:AAPL","d":["AAPL",4749.0,"NASDAQ"]},{"s":"XETR:SAP","d":["SAP",230.0,"XETR"]}]}"#.to_string()
            } else {
                r#"{"data":[
                    {"s":"NASDAQ:AAPL","d":["AAPL","Apple Inc.",326.8,-0.25,4749698141257,"Electronic Technology","NASDAQ",-7.5,-8.6,19.8]}
                ]}"#.to_string()
            };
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
    let symbols = vec!["AAPL".to_string()];
    let response = symbols_heatmap_url(&format!("http://{address}/scan"), &symbols)
        .await
        .unwrap();
    let requests = server.await.unwrap();
    assert_eq!(requests.len(), 2, "{requests:?}");
    assert!(requests[0].contains("\"left\":\"name\""), "{}", requests[0]);
    assert!(
        requests[1].contains("\"tickers\":[\"NASDAQ:AAPL\"]"),
        "{}",
        requests[1]
    );
    assert_eq!(response.data.tiles.len(), 1);
    assert_eq!(response.data.tiles[0].symbol, "NASDAQ:AAPL");
    assert!(response.data.missing.is_empty());
}

#[tokio::test]
async fn symbols_heatmap_chunks_long_lists() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let mut count = 0;
        for _ in 0..2 {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buffer = vec![0u8; 262144];
            let read = socket.read(&mut buffer).await.unwrap();
            let _request = String::from_utf8_lossy(&buffer[..read]).to_string();
            count += 1;
            let body = r#"{"data":[]}"#;
            let response = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            socket.write_all(response.as_bytes()).await.unwrap();
            socket.flush().await.ok();
        }
        count
    });
    let symbols = (0..TICKERS_CHUNK + 1)
        .map(|index| format!("NASDAQ:S{index}"))
        .collect::<Vec<_>>();
    let response = symbols_heatmap_url(&format!("http://{address}/scan"), &symbols)
        .await
        .unwrap();
    assert_eq!(server.await.unwrap(), 2);
    assert!(response.data.tiles.is_empty());
}

#[tokio::test]
async fn heatmap_reports_http_errors() {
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
    let index = index_by_id("us-spx").unwrap();
    let error = index_heatmap_url(&format!("http://{address}/scan"), index)
        .await
        .unwrap_err();
    server.await.unwrap();
    assert!(error.to_string().contains("429"), "{error}");
}

#[tokio::test]
async fn empty_symbol_lists_do_not_hit_the_network() {
    let response = symbols_heatmap_url("http://127.0.0.1:1/scan", &[])
        .await
        .unwrap();
    assert!(response.data.tiles.is_empty());
}
