use super::*;
use alpa_client::BarsCache;
use alpa_domain::{Fundamentals, ScreenRow};
use chrono::TimeDelta;
use rust_decimal::Decimal;

fn bar(close: i64) -> Bar {
    let time = Utc::now() - TimeDelta::days(1);
    Bar {
        time,
        open: Decimal::from(close),
        high: Decimal::from(close),
        low: Decimal::from(close),
        close: Decimal::from(close),
        volume: 1_000,
        trade_count: None,
        vwap: None,
    }
}

fn query() -> BarsQuery {
    BarsQuery::recent(Timeframe::Day1, BAR_LIMIT, Feed::Iex)
}

fn full_history() -> Vec<Bar> {
    (1..=i64::from(BAR_LIMIT)).map(bar).collect()
}

fn key(symbol: &str, query: &BarsQuery) -> BarKey {
    BarKey::new(symbol, query.timeframe, query.feed, query.adjustment)
}

#[test]
fn fresh_series_are_reused_and_short_or_stale_ones_are_refetched() {
    let dir = tempfile::tempdir().unwrap();
    let cache = BarsCache::new_at(dir.path());
    let query = query();
    let now = Utc::now();
    let history = full_history();

    cache
        .save(&key("AAA", &query), &history, now - TimeDelta::minutes(1))
        .unwrap();
    cache
        .save(
            &key("BBB", &query),
            &history[..10],
            now - TimeDelta::minutes(1),
        )
        .unwrap();
    cache
        .save(&key("CCC", &query), &history, now - TimeDelta::minutes(30))
        .unwrap();

    let symbols = ["AAA", "BBB", "CCC", "DDD"].map(Symbol::new).to_vec();
    let (hits, misses) = cached_series(Some(&cache), &symbols, &query, CACHE_TTL, now);

    assert_eq!(hits.len(), 1, "only the fresh full series is reused");
    assert_eq!(hits["AAA"].len(), BAR_LIMIT as usize);
    assert_eq!(
        misses
            .iter()
            .map(|symbol| symbol.as_str())
            .collect::<Vec<_>>(),
        vec!["BBB", "CCC", "DDD"],
        "short, stale, and unknown symbols all need a fetch"
    );
}

#[test]
fn a_timestamp_at_the_ttl_edge_still_counts_as_fresh() {
    let dir = tempfile::tempdir().unwrap();
    let cache = BarsCache::new_at(dir.path());
    let query = query();
    let now = Utc::now();
    cache
        .save(
            &key("AAA", &query),
            &full_history(),
            now - TimeDelta::seconds(CACHE_TTL.as_secs() as i64),
        )
        .unwrap();

    let symbols = [Symbol::new("AAA")];
    let (hits, misses) = cached_series(Some(&cache), &symbols, &query, CACHE_TTL, now);

    assert_eq!(hits.len(), 1);
    assert!(misses.is_empty());
}

#[test]
fn without_a_cache_every_symbol_is_a_miss() {
    let query = query();
    let symbols = [Symbol::new("AAA"), Symbol::new("BBB")];
    let (hits, misses) = cached_series(None, &symbols, &query, CACHE_TTL, Utc::now());

    assert!(hits.is_empty());
    assert_eq!(misses, symbols);
}

#[test]
fn fetched_series_are_written_back_with_a_timestamp() {
    let dir = tempfile::tempdir().unwrap();
    let cache = BarsCache::new_at(dir.path());
    let query = query();
    let mut batch = HashMap::new();
    batch.insert("AAA".to_string(), vec![bar(100), bar(101)]);

    store_bars(Some(&cache), &query, &batch);

    let cached = cache.load(&key("AAA", &query)).expect("written back");
    assert_eq!(cached.bars.len(), 2);
    assert!(cached.fetched_at <= Utc::now() + TimeDelta::seconds(1));

    // Without a cache the call is a harmless no-op.
    store_bars(None, &query, &batch);
}

#[test]
fn page_first_merge_fills_only_missing_fundamentals() {
    let mut result = alpa_domain::ScreenResult {
        total: 2,
        rows: vec![
            ScreenRow {
                symbol: "AAA".to_string(),
                name: String::new(),
                market_cap: None,
                price: Some(10.0),
                ..ScreenRow::default()
            },
            ScreenRow {
                symbol: "BBB".to_string(),
                name: "Local Name".to_string(),
                market_cap: Some(1.0),
                sector: "Finance".to_string(),
                ..ScreenRow::default()
            },
        ],
        ..alpa_domain::ScreenResult::default()
    };
    let map = FundamentalsMap::from([
        (
            "AAA".to_string(),
            Fundamentals {
                name: Some("Alpha Corp".to_string()),
                market_cap: Some(2.0e9),
                pe: Some(20.0),
                dividend_yield: Some(1.5),
                sector: Some("Finance".to_string()),
            },
        ),
        (
            "BBB".to_string(),
            Fundamentals {
                name: Some("Beta Corp".to_string()),
                market_cap: Some(9.0e9),
                pe: Some(30.0),
                dividend_yield: Some(2.5),
                sector: Some("Utilities".to_string()),
            },
        ),
    ]);
    merge_scan_fundamentals(&mut result, &map);
    assert_eq!(result.rows[0].name, "Alpha Corp");
    assert_eq!(result.rows[0].market_cap, Some(2.0e9));
    assert_eq!(result.rows[0].pe, Some(20.0));
    assert_eq!(result.rows[0].price, Some(10.0), "bar fields stay");
    assert_eq!(result.rows[1].name, "Local Name", "existing values win");
    assert_eq!(result.rows[1].market_cap, Some(1.0));
    assert_eq!(result.rows[1].pe, Some(30.0), "missing values are filled");
    assert_eq!(result.rows[1].sector, "Finance");
}

#[test]
fn a_long_cached_series_is_cut_to_the_requested_window() {
    let dir = tempfile::tempdir().unwrap();
    let cache = BarsCache::new_at(dir.path());
    let query = query();
    let now = Utc::now();
    // The chart's cache: far more history than this scan asked for.
    let history = (1..=600).map(bar).collect::<Vec<_>>();
    cache
        .save(&key("AAA", &query), &history, now - TimeDelta::minutes(1))
        .unwrap();

    let symbols = [Symbol::new("AAA")];
    let (hits, _) = cached_series(Some(&cache), &symbols, &query, CACHE_TTL, now);
    let series = &hits["AAA"];

    assert_eq!(series.len(), BAR_LIMIT as usize);
    // The oldest of the 600 bars is out of the window, so it cannot set the
    // 52-week low.
    let low = series
        .iter()
        .filter_map(|bar| f64::try_from(bar.low).ok())
        .reduce(f64::min)
        .unwrap();
    assert_eq!(low, f64::from(600 - BAR_LIMIT + 1));
}
