//! Movers parsing tests: provider order, value types, and missing listings.

use super::*;
use serde_json::json;

fn page() -> Value {
    json!({
        "rankType": "1d",
        "direction": -1,
        "hasMore": true,
        "latestUpdateTime": 1_798_164_600_471i64,
        "hasOtcPermission": false,
        "data": [
            {
                "ticker": {
                    "tickerId": 913254241,
                    "symbol": "SGLY",
                    "name": "Compower Ltd",
                    "disExchangeCode": "NASDAQ"
                },
                "values": {
                    "tradeTime": "2026-12-24T21:59:57.233+0000",
                    "preClose": "1.870",
                    "close": "4.240",
                    "changeRatio": "1.2674",
                    "price": "4.240",
                    "marketValue": "2374344",
                    "volume": "33393468"
                }
            },
            {
                "ticker": {
                    "tickerId": 951007513,
                    "symbol": "CLRB",
                    "disExchangeCode": "NASDAQ"
                },
                "values": {
                    "close": 1.2,
                    "changeRatio": 1.0566,
                    "volume": 150103184
                }
            },
            // An entry without a listing is skipped rather than ranked.
            {"values": {"changeRatio": "9.0"}}
        ]
    })
}

#[test]
fn a_page_keeps_the_provider_order_and_its_values() {
    let (updated_at, rows) = parse_page(page().to_string().as_bytes()).unwrap();
    assert_eq!(
        updated_at.map(|at| at.timestamp_millis()),
        Some(1_798_164_600_471)
    );
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].symbol, "SGLY");
    assert_eq!(rows[0].exchange, "NASDAQ");
    assert_eq!(rows[0].ticker_id, 913_254_241);
    assert_eq!(rows[0].price, Some(4.24));
    assert_eq!(rows[0].change_ratio, Some(1.2674));
    assert_eq!(rows[0].pre_close, Some(1.87));
    assert_eq!(rows[0].volume, Some(33_393_468.0));
    assert_eq!(
        rows[0].trade_time.map(|at| at.to_rfc3339()),
        Some("2026-12-24T21:59:57.233+00:00".to_string())
    );
    // The provider's order is the rank; the parser never re-sorts.
    assert_eq!(rows[1].symbol, "CLRB");
    assert_eq!(rows[1].change_ratio, Some(1.0566));
    // Numbers and strings are both accepted.
    assert_eq!(rows[1].price, Some(1.2));
}

#[test]
fn an_empty_ranking_is_a_page_with_no_rows() {
    let body = json!({"latestUpdateTime": 1_798_164_600_471i64, "data": []});
    let (_, rows) = parse_page(body.to_string().as_bytes()).unwrap();
    assert!(rows.is_empty());
}

#[test]
fn a_response_without_data_is_an_error() {
    assert!(parse_page(br#"{"latestUpdateTime": 1}"#).is_err());
    assert!(parse_page(b"not json").is_err());
}

#[test]
fn both_sides_name_the_route_the_provider_uses() {
    assert_eq!(MoversSide::Rise.path(), "rise");
    assert_eq!(MoversSide::Fall.path(), "fall");
    assert_eq!(MoversSide::Rise.label(), "gainers");
    assert_eq!(MoversSide::Fall.label(), "losers");
    assert_eq!(MoversSide::parse("Gainers"), Some(MoversSide::Rise));
    assert_eq!(MoversSide::parse("fall"), Some(MoversSide::Fall));
    assert_eq!(MoversSide::parse("sideways"), None);
}
