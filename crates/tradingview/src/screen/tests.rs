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
