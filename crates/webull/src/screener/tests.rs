//! Screener parsing and filter-map tests.

use super::*;
use serde_json::json;

fn page() -> Value {
    json!({
        "total": 7480,
        "fetch": 2,
        "nextFetch": 200,
        "rules": ["wlas.screener.rule.lastPrice", "wlas.screener.rule.changeRatio"],
        "items": [
            {
                "newly": false,
                "ticker": {
                    "tickerId": 913256135,
                    "symbol": "AAPL",
                    "name": "Apple Inc",
                    "disExchangeCode": "NASDAQ",
                    "close": "273.10",
                    "changeRatio": "0.0082",
                    "marketValue": "5023339351940",
                    "volume": "52710000"
                },
                "values": {"wlas.screener.rule.lastPrice": "273.02"}
            },
            {
                "newly": false,
                "ticker": {
                    "tickerId": 913257561,
                    "symbol": "NVDA",
                    "close": 187.5,
                    "marketValue": 3403920000000.0,
                    "volume": 21000000
                }
            },
            // An entry without a listing is skipped instead of becoming a row.
            {"newly": false}
        ]
    })
}

#[test]
fn a_page_keeps_the_provider_count_and_parses_rows() {
    let body = page().to_string();
    let (total, rows) = parse_page(body.as_bytes()).unwrap();
    assert_eq!(total, 7480);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].symbol, "AAPL");
    assert_eq!(rows[0].name, "Apple Inc");
    assert_eq!(rows[0].exchange, "NASDAQ");
    assert_eq!(rows[0].ticker_id, 913_256_135);
    assert_eq!(rows[0].price, Some(273.10));
    assert_eq!(rows[0].change_ratio, Some(0.0082));
    assert_eq!(rows[0].market_value, Some(5_023_339_351_940.0));
    assert_eq!(rows[0].volume, Some(52_710_000.0));
    // Numbers are accepted as numbers too, and a missing name stays empty.
    assert_eq!(rows[1].price, Some(187.5));
    assert_eq!(rows[1].name, "");
    assert_eq!(rows[1].exchange, "");
}

#[test]
fn the_price_rule_value_wins_over_the_ticker_close() {
    // A response that repeats the selected price in `values` is authoritative:
    // that is the number the rule matched, even when the snapshot differs.
    let body = json!({
        "total": 1,
        "items": [{
            "ticker": {
                "tickerId": 913256135,
                "symbol": "AAPL",
                "close": "273.10"
            },
            "values": {
                "wlas.screener.rule.price": "271.44",
                "wlas.screener.rule.lastPrice": "999.99"
            }
        }]
    });
    let (_, rows) = parse_page(body.to_string().as_bytes()).unwrap();
    assert_eq!(rows[0].price, Some(271.44));
}

#[test]
fn a_page_without_items_or_total_is_an_error() {
    assert!(parse_page(br#"{"total": 1}"#).is_err());
    assert!(parse_page(br#"{"items": []}"#).is_err());
    assert!(parse_page(br#"{"total": 1, "items": []}"#)
        .unwrap()
        .1
        .is_empty());
    assert!(parse_page(b"not json").is_err());
}

#[test]
fn a_count_carries_the_match_total_only() {
    let body = json!({"total": 1223, "nextFetch": 200}).to_string();
    assert_eq!(parse_count(body.as_bytes()).unwrap(), 1223);
    assert!(parse_count(br#"{"nextFetch": 200}"#).is_err());
}

#[test]
fn buckets_are_sorted_and_round_counts() {
    let body = json!([
        {"value": "10000000", "count": 99.0},
        {"value": "0", "count": 74.0},
        {"value": "1000000", "count": 73.4}
    ])
    .to_string();
    let buckets = parse_buckets(body.as_bytes()).unwrap();
    assert_eq!(buckets.len(), 3);
    assert_eq!(buckets[0].from, 0.0);
    assert_eq!(buckets[0].count, 74);
    assert_eq!(buckets[1].from, 1_000_000.0);
    assert_eq!(buckets[1].count, 73);
    assert_eq!(buckets[2].count, 99);
    assert!(parse_buckets(b"{}").is_err());
}

#[test]
fn a_rule_map_always_names_the_region_and_only_verified_filters() {
    let ranges = vec![
        ScreenerRange::between(ScreenerFilter::Price, 100.0, 200.0),
        ScreenerRange::at_least(ScreenerFilter::Volume, 10_000_000.0),
        // An empty range is not sent, so the route cannot read it as a filter.
        ScreenerRange::new(ScreenerFilter::MarketValue),
    ];
    let rules = rule_map(&ranges, None);
    assert_eq!(
        rules.get(REGION_RULE).and_then(Value::as_str),
        Some(REGION_US)
    );
    assert_eq!(
        rules
            .get(ScreenerFilter::Price.id())
            .and_then(Value::as_str),
        Some("gte=100&lte=200")
    );
    assert_eq!(
        rules
            .get(ScreenerFilter::Volume.id())
            .and_then(Value::as_str),
        Some("gte=10000000")
    );
    assert!(!rules.contains_key(ScreenerFilter::MarketValue.id()));
    assert_eq!(rules.len(), 3);
}

#[test]
fn a_distribution_leaves_its_own_range_out() {
    let ranges = vec![
        ScreenerRange::at_least(ScreenerFilter::MarketValue, 10_000_000_000.0),
        ScreenerRange::at_least(ScreenerFilter::Volume, 1_000_000.0),
    ];
    let rules = rule_map(&ranges, Some(ScreenerFilter::MarketValue));
    // The buckets describe the filtered universe, so the filter being
    // distributed must not narrow its own distribution.
    assert!(!rules.contains_key(ScreenerFilter::MarketValue.id()));
    assert!(rules.contains_key(ScreenerFilter::Volume.id()));
    assert!(rules.contains_key(REGION_RULE));
}

#[test]
fn range_values_keep_whole_numbers_out_of_exponent_form() {
    assert_eq!(
        ScreenerRange::at_least(ScreenerFilter::MarketValue, 10_000_000_000.0).rule_value(),
        Some("gte=10000000000".to_string())
    );
    assert_eq!(
        ScreenerRange::between(ScreenerFilter::Price, 0.5, 187.25).rule_value(),
        Some("gte=0.5&lte=187.25".to_string())
    );
    assert_eq!(ScreenerRange::new(ScreenerFilter::Price).rule_value(), None);
    assert_eq!(
        ScreenerFilter::parse("market-cap"),
        Some(ScreenerFilter::MarketValue)
    );
    assert_eq!(ScreenerFilter::parse("pe"), None);
}
