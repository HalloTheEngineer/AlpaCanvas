use super::*;
use alpa_domain::FilterOp;
use chrono::{TimeDelta, Utc};
use rust_decimal::Decimal;

fn bar(close: i64, volume: u64) -> Bar {
    Bar {
        time: Utc::now() - TimeDelta::days(1),
        open: Decimal::from(close),
        high: Decimal::from(close),
        low: Decimal::from(close),
        close: Decimal::from(close),
        volume,
        trade_count: None,
        vwap: None,
    }
}

fn row(symbol: &str, price: f64, change: f64, volume: f64, rsi: f64) -> ScreenRow {
    ScreenRow {
        symbol: symbol.to_string(),
        name: symbol.to_string(),
        price: Some(price),
        change: Some(change),
        volume: Some(volume),
        market_cap: None,
        pe: None,
        dividend_yield: None,
        sector: String::new(),
        rsi: Some(rsi),
        sma50: None,
        sma200: None,
        macd: None,
        average_volume: None,
        relative_volume: None,
        week52_high: None,
        week52_low: None,
        macd_histogram: None,
        sma50_vs_sma200: None,
        macd_cross_up: None,
        return_1m: None,
        return_3m: None,
        return_6m: None,
        return_1y: None,
        excess_1m: None,
        excess_3m: None,
        excess_6m: None,
        excess_1y: None,
        recommendation: None,
        provider_id: None,
        provider_exchange: None,
    }
}

#[test]
fn universe_prefers_caller_symbols_and_dedupes() {
    let most = vec![
        MostActive {
            symbol: "AAPL".to_string(),
            volume: 10,
            trade_count: 1,
        },
        MostActive {
            symbol: "BRK.B".to_string(),
            volume: 9,
            trade_count: 1,
        },
        MostActive {
            symbol: "BTC/USD".to_string(),
            volume: 8,
            trade_count: 1,
        },
    ];
    let movers = vec!["NVDA".to_string(), "msft".to_string()];
    let base = vec!["MSFT".to_string(), "aapl".to_string()];
    let universe = build_universe(&base, &movers, &most, 4);
    assert_eq!(universe, vec!["MSFT", "AAPL", "NVDA", "BRK.B"]);
}

#[test]
fn chartable_rejects_pairs_and_odd_symbols() {
    assert!(chartable_symbol("AAPL"));
    assert!(chartable_symbol("BRK.B"));
    assert!(!chartable_symbol("BTC/USD"));
    assert!(!chartable_symbol(""));
    assert!(!chartable_symbol("^.SPX"));
    assert!(!chartable_symbol(&"X".repeat(20)));
}

#[test]
fn filters_sort_and_paginate() {
    let query = ScreenQuery {
        filters: vec![
            ScreenFilter {
                field: ScreenField::Price,
                op: FilterOp::Greater,
                value: ScreenValue::number(10.0),
            },
            ScreenFilter {
                field: ScreenField::Rsi,
                op: FilterOp::Less,
                value: ScreenValue::number(60.0),
            },
        ],
        sort: ScreenSort {
            field: ScreenField::Price,
            descending: true,
        },
        limit: 1,
        offset: 1,
    };
    let rows = vec![
        row("LOW", 5.0, 1.0, 100.0, 40.0),
        row("AAA", 20.0, 1.0, 300.0, 30.0),
        row("BBB", 30.0, 1.0, 200.0, 50.0),
        row("CCC", 40.0, 1.0, 100.0, 70.0),
    ];
    let result = apply_query(&query, rows);
    assert_eq!(result.provider, ScreenProvider::Local);
    assert_eq!(result.total, 2);
    assert_eq!(result.rows.len(), 1);
    assert_eq!(result.rows[0].symbol, "AAA");
}

#[test]
fn text_filter_matches_plain_symbols() {
    let filter = ScreenFilter {
        field: ScreenField::Symbol,
        op: FilterOp::Equals,
        value: ScreenValue::text("aapl"),
    };
    assert!(filter_matches(
        &row("NASDAQ:AAPL", 10.0, 0.0, 0.0, 50.0),
        &filter
    ));
    assert!(!filter_matches(
        &row("NASDAQ:MSFT", 10.0, 0.0, 0.0, 50.0),
        &filter
    ));
}

#[test]
fn metrics_use_bars_and_quote_snapshot() {
    let bars = (1..=210).map(|close| bar(close, 1_000)).collect::<Vec<_>>();
    let quote = QuoteSnapshot {
        trade_at: None,
        price: Some(Decimal::from(210)),
        prev_close: Some(Decimal::from(209)),
    };
    let row = metrics("aapl", &bars, Some(&quote), Some(5_000)).unwrap();
    assert_eq!(row.symbol, "AAPL");
    assert_eq!(row.price, Some(210.0));
    assert_eq!(row.volume, Some(5_000.0));
    let change = row.change.unwrap();
    assert!((change - (1.0 / 209.0 * 100.0)).abs() < 1e-9);
    assert_eq!(row.rsi, Some(100.0));
    assert_eq!(row.sma50, Some((161..=210).sum::<i64>() as f64 / 50.0));
    assert_eq!(row.sma200, Some((11..=210).sum::<i64>() as f64 / 200.0));
    assert!(row.macd.is_some());
    assert!(row.macd_histogram.is_some());
    assert_eq!(row.average_volume, Some(1_000.0));
    assert_eq!(row.relative_volume, Some(5.0));
    assert_eq!(row.week52_high, Some(210.0));
    assert_eq!(row.week52_low, Some(1.0));
    assert_eq!(value_of(&row, ScreenField::FromWeek52High), Some(0.0));
    assert!(value_of(&row, ScreenField::FromWeek52Low).unwrap() > 0.0);
    assert!(value_of(&row, ScreenField::PriceVsSma50).is_some());
    // A steadily rising series keeps SMA 50 above SMA 200.
    assert!(row.sma50_vs_sma200.unwrap() > 0.0);
    assert_eq!(row.sma50_above_sma200(), Some(true));
    assert!(row.macd_cross_up.is_some());
    let return_1m = row.return_1m.unwrap();
    assert!((return_1m - (210.0 / 189.0 - 1.0) * 100.0).abs() < 1e-9);
    let return_3m = row.return_3m.unwrap();
    assert!((return_3m - (210.0 / 147.0 - 1.0) * 100.0).abs() < 1e-9);
    assert_eq!(value_of(&row, ScreenField::Return1M), row.return_1m);
    assert_eq!(value_of(&row, ScreenField::Return3M), row.return_3m);
    assert!(row.market_cap.is_none());
    assert!(row.sector.is_empty());
}

#[test]
fn long_trailing_returns_need_a_year_of_bars() {
    let bars = (1..=300).map(|close| bar(close, 1_000)).collect::<Vec<_>>();
    let row = metrics("AAPL", &bars, None, None).unwrap();
    let six_month = row.return_6m.unwrap();
    assert!((six_month - (300.0 / 174.0 - 1.0) * 100.0).abs() < 1e-9);
    let one_year = row.return_1y.unwrap();
    assert!((one_year - (300.0 / 48.0 - 1.0) * 100.0).abs() < 1e-9);
    // A 210-bar history is long enough for 6M but not 1Y.
    let shorter = (1..=210).map(|close| bar(close, 1_000)).collect::<Vec<_>>();
    let row = metrics("AAPL", &shorter, None, None).unwrap();
    assert!(row.return_6m.is_some());
    assert_eq!(row.return_1y, None);
    assert_eq!(row.excess_1y, None);
}

#[test]
fn excess_returns_subtract_the_benchmark_per_window() {
    let bars = (1..=300).map(|close| bar(close, 1_000)).collect::<Vec<_>>();
    let mut row = metrics("AAA", &bars, None, None).unwrap();
    // Flat benchmark that doubled over the trailing year: the close one
    // year back is 50 and the latest is 100.
    let mut bench_bars = (1..=300).map(|_| bar(100, 1)).collect::<Vec<_>>();
    bench_bars[47] = bar(50, 1);
    let bench = WindowReturns::from_bars(&bench_bars);
    assert_eq!(bench.y1, Some(100.0));
    assert_eq!(bench.m1, Some(0.0));
    apply_excess_returns(&mut row, &bench);
    let expected = row.return_1y.unwrap() - 100.0;
    assert!((row.excess_1y.unwrap() - expected).abs() < 1e-9);
    assert!(row.excess_1y.unwrap() > 0.0, "AAA beat the benchmark");
    // A flat benchmark leaves the shorter windows equal to the raw return.
    assert_eq!(row.excess_1m, row.return_1m);
}

#[test]
fn missing_benchmark_leaves_excess_blank() {
    let bars = (1..=300).map(|close| bar(close, 1_000)).collect::<Vec<_>>();
    let mut row = metrics("AAA", &bars, None, None).unwrap();
    apply_excess_returns(&mut row, &WindowReturns::default());
    assert_eq!(row.excess_1m, None);
    assert_eq!(row.excess_3m, None);
    assert_eq!(row.excess_6m, None);
    assert_eq!(row.excess_1y, None);
}

#[test]
fn excess_filters_and_sorts_use_the_relative_field() {
    let mut winner = row("AAA", 10.0, 0.0, 0.0, 50.0);
    winner.excess_1y = Some(12.0);
    let mut loser = row("BBB", 10.0, 0.0, 0.0, 50.0);
    loser.excess_1y = Some(-8.0);
    let beat_market = ScreenFilter {
        field: ScreenField::Excess1Y,
        op: FilterOp::Greater,
        value: ScreenValue::number(0.0),
    };
    assert!(filter_matches(&winner, &beat_market));
    assert!(!filter_matches(&loser, &beat_market));
    let query = ScreenQuery {
        sort: ScreenSort {
            field: ScreenField::Excess1Y,
            descending: true,
        },
        ..ScreenQuery::default()
    };
    let rows = apply_query(&query, vec![loser, winner]).rows;
    assert_eq!(rows[0].symbol, "AAA");
    assert_eq!(rows[1].symbol, "BBB");
}

#[test]
fn metrics_fall_back_to_bars_without_a_quote() {
    let bars = (1..=30).map(|close| bar(close, 10)).collect::<Vec<_>>();
    let row = metrics("MSFT", &bars, None, None).unwrap();
    assert_eq!(row.price, Some(30.0));
    assert_eq!(row.volume, Some(10.0));
    assert!(row.change.is_some());
    assert!(row.sma50.is_none());
    let return_1m = row.return_1m.unwrap();
    assert!((return_1m - (30.0 / 9.0 - 1.0) * 100.0).abs() < 1e-9);
    assert_eq!(row.return_3m, None);
}

#[test]
fn derived_filters_use_price_vs_sma_and_histogram() {
    let mut strong = row("AAA", 120.0, 2.0, 300.0, 60.0);
    strong.sma50 = Some(100.0);
    strong.macd_histogram = Some(0.8);
    let mut weak = row("BBB", 80.0, -2.0, 100.0, 40.0);
    weak.sma50 = Some(100.0);
    weak.macd_histogram = Some(-0.4);
    let above_sma = ScreenFilter {
        field: ScreenField::PriceVsSma50,
        op: FilterOp::Greater,
        value: ScreenValue::number(0.0),
    };
    let positive_hist = ScreenFilter {
        field: ScreenField::MacdHistogram,
        op: FilterOp::Greater,
        value: ScreenValue::number(0.0),
    };
    assert!(filter_matches(&strong, &above_sma));
    assert!(!filter_matches(&weak, &above_sma));
    assert!(filter_matches(&strong, &positive_hist));
    assert!(!filter_matches(&weak, &positive_hist));
}

#[test]
fn missing_values_sort_last() {
    let mut rows = vec![
        row("A", 1.0, 0.0, 0.0, 50.0),
        ScreenRow {
            symbol: "B".to_string(),
            price: None,
            ..row("B", 0.0, 0.0, 0.0, 50.0)
        },
        row("C", 3.0, 0.0, 0.0, 50.0),
    ];
    let query = ScreenQuery {
        sort: ScreenSort {
            field: ScreenField::Price,
            descending: true,
        },
        ..ScreenQuery::default()
    };
    rows = apply_query(&query, rows).rows;
    assert_eq!(rows[0].symbol, "C");
    assert_eq!(rows[1].symbol, "A");
    assert_eq!(rows[2].symbol, "B");
}

#[test]
fn cross_up_needs_a_signed_change() {
    assert_eq!(cross_up(&slice(&[None, Some(-0.4), Some(0.2)])), Some(true));
    assert_eq!(
        cross_up(&slice(&[None, Some(0.2), Some(-0.1)])),
        Some(false)
    );
    assert_eq!(cross_up(&slice(&[None, Some(0.1), Some(0.2)])), Some(false));
    assert_eq!(cross_up(&[None, None]), None);
}

#[test]
fn sma_regime_and_cross_filters_are_ordered() {
    let mut golden = row("AAA", 10.0, 0.0, 0.0, 50.0);
    golden.sma50_vs_sma200 = Some(3.0);
    golden.macd_cross_up = Some(false);
    let mut crossing = row("BBB", 10.0, 0.0, 0.0, 50.0);
    crossing.sma50_vs_sma200 = Some(-1.0);
    crossing.macd_cross_up = Some(true);
    let regime = ScreenFilter {
        field: ScreenField::Sma50VsSma200,
        op: FilterOp::Greater,
        value: ScreenValue::number(0.0),
    };
    assert!(filter_matches(&golden, &regime));
    assert!(!filter_matches(&crossing, &regime));
    let cross = ScreenFilter {
        field: ScreenField::MacdCrossUp,
        op: FilterOp::Greater,
        value: ScreenValue::number(0.0),
    };
    assert!(filter_matches(&crossing, &cross));
    assert!(!filter_matches(&golden, &cross));
}

fn slice(values: &[Option<f64>]) -> Vec<Option<f64>> {
    values.to_vec()
}

#[test]
fn fundamentals_fill_only_the_fundamental_fields() {
    let bars = (1..=30).map(|close| bar(close, 10)).collect::<Vec<_>>();
    let mut row = metrics("AAPL", &bars, None, None).unwrap();
    let price = row.price;
    let rsi = row.rsi;
    merge_fundamentals(
        &mut row,
        Some(&Fundamentals {
            name: Some(" Apple Inc. ".to_string()),
            market_cap: Some(3e12),
            pe: Some(38.5),
            dividend_yield: Some(0.44),
            sector: Some("Electronic Technology".to_string()),
        }),
    );
    assert_eq!(row.name, "Apple Inc.");
    assert_eq!(row.market_cap, Some(3e12));
    assert_eq!(row.pe, Some(38.5));
    assert_eq!(row.dividend_yield, Some(0.44));
    assert_eq!(row.sector, "Electronic Technology");
    assert_eq!(row.price, price);
    assert_eq!(row.rsi, rsi);
    assert_eq!(row.volume, Some(10.0));
}

#[test]
fn fundamentals_never_overwrite_bar_values() {
    let bars = (1..=30).map(|close| bar(close, 10)).collect::<Vec<_>>();
    let mut bar_row = metrics("MSFT", &bars, None, None).unwrap();
    bar_row.name = "Microsoft Corporation".to_string();
    bar_row.market_cap = Some(1.0);
    bar_row.sector = "Technology Services".to_string();
    merge_fundamentals(
        &mut bar_row,
        Some(&Fundamentals {
            name: Some("Other".to_string()),
            market_cap: Some(9e12),
            pe: Some(23.5),
            dividend_yield: None,
            sector: Some("Finance".to_string()),
        }),
    );
    assert_eq!(bar_row.name, "Microsoft Corporation");
    assert_eq!(bar_row.market_cap, Some(1.0));
    assert_eq!(bar_row.sector, "Technology Services");
    assert_eq!(bar_row.pe, Some(23.5));
    assert_eq!(bar_row.dividend_yield, None);
}

#[test]
fn missing_fundamentals_leave_rows_untouched() {
    let bars = (1..=30).map(|close| bar(close, 10)).collect::<Vec<_>>();
    let plain = metrics("NVDA", &bars, None, None).unwrap();
    let mut row = plain.clone();
    merge_fundamentals(&mut row, None);
    merge_fundamentals(&mut row, Some(&Fundamentals::default()));
    // An asset name is not supplied by the caller here, so no name is set.
    assert_eq!(row.name, plain.name);
    assert_eq!(row.market_cap, plain.market_cap);
    assert_eq!(row.pe, plain.pe);
    assert_eq!(row.sector, plain.sector);
}

#[test]
fn fundamental_filters_work_when_fundamentals_exist() {
    let mut cheap = row("AAA", 10.0, 0.0, 0.0, 50.0);
    cheap.market_cap = Some(2e9);
    cheap.sector = "Finance".to_string();
    let mut rich = row("BBB", 10.0, 0.0, 0.0, 50.0);
    rich.market_cap = Some(2e12);
    rich.sector = "Energy Minerals".to_string();
    let cap = ScreenFilter {
        field: ScreenField::MarketCap,
        op: FilterOp::Between,
        value: ScreenValue::range(1e9, 1e10),
    };
    let sector = ScreenFilter {
        field: ScreenField::Sector,
        op: FilterOp::Equals,
        value: ScreenValue::text("finance"),
    };
    assert!(filter_matches(&cheap, &cap));
    assert!(!filter_matches(&rich, &cap));
    assert!(filter_matches(&cheap, &sector));
    assert!(!filter_matches(&rich, &sector));
    let query = ScreenQuery {
        filters: vec![cap],
        sort: ScreenSort {
            field: ScreenField::MarketCap,
            descending: true,
        },
        ..ScreenQuery::default()
    };
    let result = apply_query(&query, vec![rich, cheap]);
    assert_eq!(result.total, 1);
    assert_eq!(result.rows[0].symbol, "AAA");
}
