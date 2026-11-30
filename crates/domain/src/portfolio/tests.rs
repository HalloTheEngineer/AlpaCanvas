use super::*;
use chrono::{DateTime, NaiveDate};
use rust_decimal::Decimal;
use std::collections::HashMap;

fn history(
    equity: &[Option<Decimal>],
    timestamps: &[i64],
    base: Option<Decimal>,
    cashflow: HashMap<String, Vec<Option<Decimal>>>,
) -> PortfolioHistory {
    let response = PortfolioHistoryResponse {
        base_value: base,
        base_value_asof: None,
        equity: equity.to_vec(),
        cashflow,
        timestamp: timestamps.to_vec(),
        timeframe: Some("1D".to_string()),
    };
    PortfolioHistory::from_response(
        response,
        EquityRange::preset(PortfolioRange::Month),
        IntradayReporting::MarketHours,
    )
}

#[test]
fn ranges_map_to_api_periods_and_timeframes() {
    assert_eq!(PortfolioRange::Day.period(), "1D");
    assert_eq!(PortfolioRange::Day.timeframe(), "1Min");
    assert_eq!(PortfolioRange::Year.period(), "1A");
    assert_eq!(PortfolioRange::Year.timeframe(), "1D");
    assert_eq!(PortfolioRange::All.to_string(), "all");
    assert_eq!(PortfolioRange::All.label(), "ALL");
    assert_eq!(
        "3m".parse::<PortfolioRange>().unwrap(),
        PortfolioRange::Quarter
    );
}

#[test]
fn custom_ranges_choose_resolution_and_cache_key() {
    let start = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
    let end = NaiveDate::from_ymd_opt(2026, 1, 31).unwrap();
    let range = EquityRange::Custom { start, end };
    assert_eq!(range.timeframe(), "1D");
    assert_eq!(range.cache_key(), "custom-20260101-20260131");
    assert_eq!(range.description(), "Jan 1 – Jan 31");
    assert!(range.is_valid());
    assert!(!EquityRange::Custom {
        start: end,
        end: start
    }
    .is_valid());

    let two_days = EquityRange::Custom {
        start,
        end: NaiveDate::from_ymd_opt(2026, 1, 2).unwrap(),
    };
    assert_eq!(two_days.timeframe(), "1Min");
    let seven_days = EquityRange::Custom {
        start,
        end: NaiveDate::from_ymd_opt(2026, 1, 7).unwrap(),
    };
    assert_eq!(seven_days.timeframe(), "5Min");
    let thirty_days = EquityRange::Custom {
        start,
        end: NaiveDate::from_ymd_opt(2026, 1, 30).unwrap(),
    };
    assert_eq!(thirty_days.timeframe(), "1H");
    let thirty_one_days = EquityRange::Custom {
        start,
        end: NaiveDate::from_ymd_opt(2026, 1, 31).unwrap(),
    };
    assert_eq!(thirty_one_days.timeframe(), "1D");
}

#[test]
fn response_skips_nulls_and_sorts_by_time() {
    let history = history(
        &[
            Some(Decimal::from(3)),
            None,
            Some(Decimal::from(2)),
            Some(Decimal::from(5)),
        ],
        &[300, 400, 100, 200],
        Some(Decimal::from(2)),
        HashMap::new(),
    );
    assert_eq!(history.points.len(), 3);
    assert_eq!(history.points[0].equity, Decimal::from(2));
    assert_eq!(history.points[1].equity, Decimal::from(5));
    assert_eq!(history.points[2].equity, Decimal::from(3));
    assert_eq!(history.change(), Some(Decimal::from(1)));
    assert_eq!(history.change_pct(), Some(Decimal::new(5, 1)));
    assert_eq!(history.high(), Some(Decimal::from(5)));
    assert_eq!(history.low(), Some(Decimal::from(2)));
}

#[test]
fn missing_base_falls_back_to_first_point() {
    let history = history(
        &[Some(Decimal::from(10)), Some(Decimal::from(12))],
        &[1, 2],
        None,
        HashMap::new(),
    );
    assert_eq!(history.base(), Some(Decimal::from(10)));
    assert_eq!(history.change(), Some(Decimal::from(2)));
}

#[test]
fn null_cashflow_is_accepted() {
    let response: PortfolioHistoryResponse = serde_json::from_str(
        r#"{"base_value":100,"equity":[100,101],"cashflow":null,"timestamp":[1,2],"timeframe":"1D"}"#,
    )
    .unwrap();
    let history = PortfolioHistory::from_response(
        response,
        EquityRange::preset(PortfolioRange::Month),
        IntradayReporting::MarketHours,
    );
    assert_eq!(history.points.len(), 2);
    assert!(history.cashflows.iter().all(|flow| flow.is_zero()));
}

fn point(timestamp: i64, value: i64) -> EquityPoint {
    EquityPoint {
        time: DateTime::from_timestamp(timestamp, 0).unwrap(),
        equity: Decimal::from(value),
    }
}

fn date_timestamp(year: i32, month: u32, day: u32) -> i64 {
    NaiveDate::from_ymd_opt(year, month, day)
        .unwrap()
        .and_hms_opt(0, 0, 0)
        .unwrap()
        .and_utc()
        .timestamp()
}

#[test]
fn benchmark_ignores_bars_before_the_equity_window() {
    let equity = vec![
        point(date_timestamp(2026, 1, 3), 1000),
        point(date_timestamp(2026, 1, 4), 1100),
    ];
    let benchmark = BenchmarkSeries {
        symbol: "SPY".to_string(),
        points: vec![
            point(date_timestamp(2026, 1, 1), 50),
            point(date_timestamp(2026, 1, 3), 100),
            point(date_timestamp(2026, 1, 4), 110),
        ],
    };
    assert_eq!(
        benchmark.aligned_closes(&equity, true),
        vec![Some(100.0), Some(110.0)]
    );
    assert_eq!(
        benchmark.normalized_dollars(&equity, true),
        vec![Some(1000.0), Some(1100.0)]
    );
    assert!((benchmark.period_return(&equity, true).unwrap() - 0.1).abs() < 1e-9);
}

#[test]
fn benchmark_forward_fills_intraday_gaps() {
    let start = date_timestamp(2026, 1, 2);
    let equity = vec![
        point(start + 14 * 3600 + 30 * 60, 1000),
        point(start + 14 * 3600 + 45 * 60, 1050),
        point(start + 15 * 3600, 1100),
    ];
    let benchmark = BenchmarkSeries {
        symbol: "SPY".to_string(),
        points: vec![
            point(start + 13 * 3600, 90),
            point(start + 14 * 3600 + 30 * 60, 100),
            point(start + 15 * 3600, 105),
        ],
    };
    assert_eq!(
        benchmark.aligned_closes(&equity, false),
        vec![Some(100.0), Some(100.0), Some(105.0)]
    );
    assert_eq!(
        benchmark.normalized_dollars(&equity, false),
        vec![Some(1000.0), Some(1000.0), Some(1050.0)]
    );
    assert!((benchmark.period_return(&equity, false).unwrap() - 0.05).abs() < 1e-9);
}

#[test]
fn benchmark_handles_empty_unsorted_and_out_of_window_bars() {
    let equity = vec![
        point(date_timestamp(2026, 1, 3), 1000),
        point(date_timestamp(2026, 1, 4), 1100),
    ];
    let empty = BenchmarkSeries {
        symbol: "SPY".to_string(),
        points: Vec::new(),
    };
    assert_eq!(empty.aligned_closes(&equity, true), vec![None, None]);
    assert!(empty.normalized_dollars(&equity, true).is_empty());
    assert!(empty.period_return(&equity, true).is_none());

    let before = BenchmarkSeries {
        symbol: "SPY".to_string(),
        points: vec![point(date_timestamp(2026, 1, 1), 50)],
    };
    assert_eq!(before.aligned_closes(&equity, true), vec![None, None]);

    let unsorted = BenchmarkSeries {
        symbol: "SPY".to_string(),
        points: vec![
            point(date_timestamp(2026, 1, 4), 110),
            point(date_timestamp(2026, 1, 3), 100),
        ],
    };
    assert_eq!(
        unsorted.aligned_closes(&equity, true),
        vec![Some(100.0), Some(110.0)]
    );
}

#[test]
fn window_return_uses_the_displayed_points() {
    let history = history(
        &[Some(Decimal::from(100)), Some(Decimal::from(120))],
        &[date_timestamp(2026, 1, 2), date_timestamp(2026, 1, 3)],
        Some(Decimal::from(90)),
        HashMap::new(),
    );
    assert!((history.window_return(false).unwrap() - 0.2).abs() < 1e-9);
    assert!(
        (history.performance(false).period_return.unwrap() - (120.0 / 90.0 - 1.0)).abs() < 1e-9
    );
}

#[test]
fn cashflows_are_removed_relative_to_the_first_point() {
    let mut cashflow = HashMap::new();
    cashflow.insert(
        "CSD".to_string(),
        vec![
            Some(Decimal::ZERO),
            Some(Decimal::from(50)),
            Some(Decimal::ZERO),
        ],
    );
    cashflow.insert(
        "DIV".to_string(),
        vec![
            Some(Decimal::ZERO),
            Some(Decimal::from(25)),
            Some(Decimal::ZERO),
        ],
    );
    let history = history(
        &[
            Some(Decimal::from(100)),
            Some(Decimal::from(150)),
            Some(Decimal::from(160)),
        ],
        &[1, 2, 3],
        Some(Decimal::from(100)),
        cashflow,
    );
    let raw = history.summary(false);
    assert_eq!(raw.change, Some(Decimal::from(60)));
    let adjusted = history.summary(true);
    assert_eq!(adjusted.latest, Some(Decimal::from(110)));
    assert_eq!(adjusted.base, Some(Decimal::from(100)));
    assert_eq!(adjusted.change, Some(Decimal::from(10)));
    assert_eq!(adjusted.change_pct, Some(Decimal::new(1, 1)));
    assert!(history.has_cashflows());
}

#[test]
fn performance_computes_returns_and_drawdown() {
    let history = history(
        &[
            Some(Decimal::from(100)),
            Some(Decimal::from(120)),
            Some(Decimal::from(90)),
            Some(Decimal::from(110)),
            Some(Decimal::from(130)),
        ],
        &[1, 86_401, 172_801, 259_201, 345_601],
        Some(Decimal::from(100)),
        HashMap::new(),
    );
    let performance = history.performance(false);
    assert!((performance.period_return.unwrap() - 0.3).abs() < 1e-9);
    let drawdown = performance.max_drawdown.unwrap();
    assert!((drawdown.fraction - 0.25).abs() < 1e-9);
    assert!((performance.best_day.unwrap().fraction - (110.0 / 90.0 - 1.0)).abs() < 1e-9);
    assert!((performance.worst_day.unwrap().fraction + 0.25).abs() < 1e-9);
    assert_eq!(performance.positive_days, 3);
    assert_eq!(performance.total_days, 4);
    assert!(performance.volatility.unwrap() > 0.0);
    assert_eq!(performance.monthly_returns.len(), 1);
}

#[test]
fn adjusted_performance_removes_external_flows() {
    let mut cashflow = HashMap::new();
    cashflow.insert(
        "CSD".to_string(),
        vec![
            Some(Decimal::ZERO),
            Some(Decimal::from(50)),
            Some(Decimal::ZERO),
        ],
    );
    let history = history(
        &[
            Some(Decimal::from(100)),
            Some(Decimal::from(150)),
            Some(Decimal::from(160)),
        ],
        &[1, 2, 3],
        Some(Decimal::from(100)),
        cashflow,
    );
    let performance = history.performance(true);
    assert!((performance.period_return.unwrap() - 0.1).abs() < 1e-9);
    assert!(performance.max_drawdown.is_none());
}

#[test]
fn monthly_returns_span_calendar_months() {
    fn timestamp(year: i32, month: u32, day: u32) -> i64 {
        NaiveDate::from_ymd_opt(year, month, day)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap()
            .and_utc()
            .timestamp()
    }
    let history = history(
        &[
            Some(Decimal::from(100)),
            Some(Decimal::from(110)),
            Some(Decimal::from(121)),
        ],
        &[
            timestamp(2026, 1, 1),
            timestamp(2026, 1, 31),
            timestamp(2026, 2, 28),
        ],
        Some(Decimal::from(100)),
        HashMap::new(),
    );
    let performance = history.performance(false);
    assert_eq!(performance.monthly_returns.len(), 2);
    assert!((performance.monthly_returns[0].fraction - 0.1).abs() < 1e-9);
    assert!((performance.monthly_returns[1].fraction - 0.1).abs() < 1e-9);
}

#[test]
fn cashflows_without_aligned_data_fall_back_to_raw() {
    let mut cashflow = HashMap::new();
    cashflow.insert("CSD".to_string(), vec![Some(Decimal::from(50))]);
    let history = history(
        &[Some(Decimal::from(100)), Some(Decimal::from(150))],
        &[1, 2],
        Some(Decimal::from(100)),
        cashflow,
    );
    assert_eq!(history.adjusted_points(), history.points);
}
